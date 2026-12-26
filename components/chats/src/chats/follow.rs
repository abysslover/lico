//! Following a conversation that another process holds (`M25-P32`). A session whose conversation is driven by another process (the owner has it open in a terminal, `held.rs`) is read-only in
//! Lico, and until now its tab was a photograph of the record at the moment of opening: what the other process said afterwards never appeared. The host looks at such a session about every
//! two seconds, **only while a window is subscribed to it**, and appends what was said since its last look as lines of the session's log, with the time each thing was said (`append_at`,
//! `M25-P31`), so the tab grows by itself and the gutter shows the real time.
//!
//! What it reads is what the program itself keeps and nothing else: for `agy` its store with the write-ahead log (`lico-agy-store`), for Claude and Codex the record file from the offset where it
//! stopped. It never writes any of them. Where it stopped is kept in a small file of its own beside the session's log (`lico_agy_store::cursor`), so that a host that was restarted goes on from
//! there; a session that has no such file starts from the end of the record as it is (nothing before it is invented). The work is bounded: one look per session per two seconds, at most
//! 256 KiB of a record or 40 sayings of a store each time (a longer stretch is taken over the next looks, oldest first), no look at a record that did not change, and none at a session no
//! window shows.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::port::AccountsPort;
use lico_agy_store::{cursor, Limits, Reader};
use lico_core::core::Shared;
use lico_core::session::Session;

use super::seed::{locate_codex_file, turn_lines};
use lico_sayings::{read_turns, Turn};
use super::{open_regular_nofollow, MAX_SEED_BYTES};
use crate::native::unbound_codex_home;

/// How often the sessions are looked at.
const EVERY: Duration = Duration::from_secs(2);

/// The same, as the host uses it: `LICO_FOLLOW_EVERY_MS` (from 100 ms to the two seconds above, never longer) lets a test host look sooner; read once.
fn every() -> Duration {
    static D: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *D.get_or_init(|| lico_util::knob::shortened("LICO_FOLLOW_EVERY_MS", Duration::from_millis(100), EVERY))
}
/// How long a saying that the program is still writing is waited for before it is taken as it is.
const WAIT: Duration = Duration::from_secs(120);
/// What one look at a store takes: sayings, bytes of their text, steps looked at.
const STORE: Limits = Limits { said: 40, bytes: MAX_SEED_BYTES as usize, rows: 20_000 };

enum Source {
    Store(Reader),
    Record { file: File, provider: &'static str },
}

/// What is kept of one session between two looks.
struct Track {
    source: Source,
    dir: PathBuf,
    session: String,
    /// The time of the last saying taken: one that has no time of its own is said then.
    last_at: Option<u64>,
    /// Since when a saying that the program is writing is waited for.
    waiting: Option<Instant>,
    /// What the store looked like at the last look that found nothing more to read.
    seen: Option<[u64; 4]>,
}

/// What a session needs to be looked at, taken while its lock is held and used after it is let go.
struct Want {
    provider: &'static str,
    conversation: String,
    account: Option<String>,
    dir: PathBuf,
    session: String,
}

fn want(session: &Session) -> Option<Want> {
    if session.purged || session.provider.is_empty() || session.subs.is_empty() {
        return None; // only a session that a window shows is followed
    }
    let conversation = session.codex_thread.clone()?;
    lico_host_guard::held::held_by(session.provider, &conversation)?; // only a conversation that another process drives: Lico's own program writes the log of its own
    Some(Want { provider: session.provider, conversation, account: session.account.clone(), dir: session.log_view().dir.clone(), session: session.id.clone() })
}

/// The home a program keeps its record in: the private one of the account, else the one the host uses when no account is named.
fn home_of(shared: &Shared, account: Option<&str>, port: &dyn AccountsPort, unbound: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
    match account {
        Some(acc) => port.provider_home(shared, acc),
        None => unbound(),
    }
}

fn source(shared: &Shared, want: &Want, port: &dyn AccountsPort) -> Option<Source> {
    let account = want.account.as_deref();
    if account.is_some_and(|a| port.ssh_host(shared, a).is_some()) {
        return None; // a record on another machine is not read from here
    }
    match want.provider {
        "agy" => Some(Source::Store(Reader::new(lico_agy_store::store_path(&home_of(shared, account, port, super::agy::home)?, &want.conversation)?))),
        "claude" => {
            let file = lico_claude_record::locate(&crate::claude_home::home_of(shared, account, port)?, &want.conversation).ok()?;
            Some(Source::Record { file, provider: "claude" })
        }
        "codex" => {
            let home = home_of(shared, account, port, unbound_codex_home)?;
            let (file, _, _) = open_regular_nofollow(&locate_codex_file(&home, &want.conversation)?)?;
            Some(Source::Record { file, provider: "codex" })
        }
        _ => None,
    }
}

impl Track {
    /// What was said since the last look, oldest first, and where the look ended (`None` when it stays where it was).
    fn look(&mut self) -> (Vec<Turn>, Option<i64>) {
        let (dir, session) = (self.dir.clone(), self.session.clone());
        match &mut self.source {
            Source::Store(reader) => {
                let Some(signature) = reader.signature() else { return (Vec::new(), None) };
                let Some(pos) = cursor::read_pos(&dir, &session) else {
                    // no place yet: from here on, what is said is followed, and what was said before is not invented
                    return (Vec::new(), reader.newest().ok().flatten());
                };
                if self.seen == Some(signature) && self.waiting.is_none() {
                    return (Vec::new(), None); // the store did not change since the look that found nothing more
                }
                let hold = self.waiting.map_or(true, |since| since.elapsed() < WAIT);
                match reader.read_after(pos, STORE, hold) {
                    Ok(found) => {
                        self.waiting = if found.unfinished { self.waiting.or(Some(Instant::now())) } else { None };
                        self.seen = if found.more { None } else { Some(signature) };
                        let turns = found.said.into_iter().map(|s| (s.user, s.text, u64::try_from(s.at).ok().filter(|at| *at > 0))).collect();
                        (turns, (found.reached != pos).then_some(found.reached))
                    }
                    Err(_) => {
                        self.seen = None; // it is read again at the next look (a store that is changing, or one that is not read now)
                        (Vec::new(), None)
                    }
                }
            }
            Source::Record { file, provider } => {
                let Ok(len) = file.metadata().map(|m| m.len()) else { return (Vec::new(), None) };
                let Some(pos) = cursor::read_pos(&dir, &session).and_then(|p| u64::try_from(p).ok()) else {
                    return (Vec::new(), i64::try_from(len).ok());
                };
                if len < pos {
                    return (Vec::new(), i64::try_from(len).ok()); // the record is not the one it was: from its end
                }
                if len == pos {
                    return (Vec::new(), None);
                }
                let want = (len - pos).min(MAX_SEED_BYTES) as usize;
                let mut buf = vec![0u8; want];
                if file.read_exact_at(&mut buf, pos).is_err() {
                    return (Vec::new(), None);
                }
                let end = match buf.iter().rposition(|b| *b == b'\n') {
                    Some(at) => at + 1,
                    None if want as u64 == MAX_SEED_BYTES => want, // a line longer than a look: its pieces are not lines of the record, and are passed
                    None => return (Vec::new(), None), // a line that is not finished: it is waited for
                };
                (read_turns(provider, &buf[..end], false), i64::try_from(pos + end as u64).ok())
            }
        }
    }
}

/// One look at every session that is followed. Nothing is held across the reading: the lock of a session is taken to ask what to follow and again to write what was found.
fn tick(shared: &Shared, tracks: &mut HashMap<String, Track>, port: &dyn AccountsPort) {
    let sessions: Vec<_> = shared.sessions.read().unwrap().clone();
    let mut followed = HashSet::new();
    for session in sessions {
        let Some(wanted) = session.try_lock().ok().and_then(|s| want(&s)) else { continue };
        followed.insert(wanted.session.clone());
        if !tracks.contains_key(&wanted.session) {
            let Some(source) = source(shared, &wanted, port) else { continue };
            tracks.insert(wanted.session.clone(), Track { source, dir: wanted.dir.clone(), session: wanted.session.clone(), last_at: None, waiting: None, seen: None });
        }
        let Some(track) = tracks.get_mut(&wanted.session) else { continue };
        let (turns, pos) = track.look();
        if !turns.is_empty() {
            let mut s = session.lock().unwrap();
            if s.purged {
                continue;
            }
            for (user, text, at) in turns {
                let at = at.or(track.last_at);
                track.last_at = at;
                for line in turn_lines(user, &text) {
                    s.append_at(line.into_bytes(), at); // the time it was said, as when a conversation is opened (`M25-P31`)
                }
            }
        }
        if let Some(pos) = pos {
            cursor::write_pos(&track.dir, &track.session, pos); // after the lines are in the log: a stop between the two shows a line twice and never loses one
        }
    }
    tracks.retain(|session, _| followed.contains(session)); // a session that is no longer shown or held starts again from where the file says
}

/// Starts the follower: one thread, one look every two seconds.
pub fn start(shared: Arc<Shared>, port: Arc<dyn AccountsPort>) {
    std::thread::spawn(move || {
        let mut tracks: HashMap<String, Track> = HashMap::new();
        let mut lookers = HashMap::new();
        loop {
            std::thread::sleep(every());
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tick(&shared, &mut tracks, port.as_ref()))).is_err() {
                tracks.clear(); // a look that failed is made again from the files
            }
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| super::helpers::tick(&shared, &mut lookers, port.as_ref()))).is_err() {
                lookers.clear();
            }
        }
    });
}

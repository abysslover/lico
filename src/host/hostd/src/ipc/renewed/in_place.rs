//! A pressed Exit and Continue of Claude, and one that comes by itself, that stays in the program which runs (M36-P02): its conversation is emptied, and what it has under way goes on. The hand-over stands on
//! the disk before the program is asked. The program says when it is empty; in that very step, before anything else of it is read, the session goes on in the new conversation (`emptied`). A program that says
//! nothing is not taken for one that refused: the hand-over and what was asked stay, and a late word finishes it.

use super::*;
use crate::continuation::handoff::{since_then, Way, Who};
use crate::input;
use crate::program::Given;
use crate::session::compacts;

/// How long the program may take to say that it is empty, until the session is free again without its word. A new build of the host waits longer than that for a change to end, and finds the session free.
const PATIENCE: Duration = Duration::from_secs(10);
const _: () = assert!(PATIENCE.as_secs() < crate::renew::CHANGES.as_secs());
/// How long a press waits until the program has begun on what it was given while it rested: only the program has that.
const BEGINS_ON_IT: Duration = Duration::from_secs(1);
/// How much is told of what was said after the words were made.
const SINCE: usize = 2_000;
/// How often the words are made again because something was said meanwhile.
const TIMES: usize = 3;

/// (`LICO_EMPTIES_MS`: for the tests)
fn patience() -> Duration {
    static SAID: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *SAID.get_or_init(|| std::env::var("LICO_EMPTIES_MS").ok().and_then(|ms| ms.parse().ok()).map_or(PATIENCE, Duration::from_millis))
}

pub(super) fn stays(s: &Session) -> bool {
    shorter::stays(s) || crate::program::of_link(s).is_some_and(|program| program.stays(s))
}

/// How the emptying went.
#[derive(PartialEq)]
pub(super) enum Done {
    Emptied,
    /// No word of it yet: the session is free, and the word may still come.
    Late,
    Refused,
    /// The program is gone, and the session waits for what is done about it.
    Ended,
    /// The program goes over to the next build of the host, which hears its word.
    HandedOver,
}

/// Asks the program of `s` to empty its conversation, which stands above the record `known` in the words `text`, and waits for its word. `cuts`: a turn runs that is to go on.
pub(super) fn empties(shared: &Shared, found: &Arc<Mutex<Session>>, mut s: MutexGuard<Session>, known: i64, text: &str, cuts: bool) -> Result<Done, &'static str> {
    let told = if s.driver.is_some() { shorter::empties(shared, &mut s, text)? } else { crate::program::of_link(&s).ok_or("session_disconnected")?.empties(&mut s, text, cuts)? };
    (s.going_on, s.emptying) = (true, Some(known));
    crate::flags::mark_dirty();
    let within = if shorter::waits_for_an_answer(&s) { Duration::ZERO } else { patience() };
    drop(s);
    let first = told.recv_timeout(within);
    let mut s = found.lock().unwrap();
    let said = match first {
        Err(RecvTimeoutError::Timeout) => told.recv_timeout(Duration::ZERO), // (it may have come just now)
        said => said,
    };
    Ok(match said {
        Ok(Emptied::Yes) => Done::Emptied,
        Ok(Emptied::No) => Done::Refused,
        Err(_) if handed_over() => Done::HandedOver, // (nobody can tell here whether the program ended or only went over)
        Err(RecvTimeoutError::Disconnected) => Done::Ended,
        Err(RecvTimeoutError::Timeout) => {
            waits_on(&mut s);
            eprintln!("lico-host: renewed: no word of the program yet session={}", s.id);
            Done::Late
        }
    })
}

fn refused(s: &Session) -> &'static str { if s.driver.is_some() { shorter::FAILED } else { "option_unavailable" } }

/// The same when nobody pressed (`renewed::by_itself`), with the words `text` for the program that runs: on the disk stand the ones for a later one. A program that ends meanwhile leaves the session closed at the beginning of its new conversation, for its next start.
pub(super) fn by_itself(shared: &Shared, found: &Arc<Mutex<Session>>, s: MutexGuard<Session>, known: i64, text: &str) -> Result<(), &'static str> {
    let refused = refused(&s);
    match empties(shared, found, s, known, text, false).inspect_err(|_| crate::ipc::smooth::put_back(shared, &found.lock().unwrap()))? {
        Done::Emptied | Done::Late => return Ok(()),
        Done::Refused => return Err(refused), // (it goes on in the conversation it was in)
        Done::HandedOver => return Err("stopping"),
        Done::Ended => {}
    }
    let mut s = found.lock().unwrap();
    if s.cut && !s.closes { goes_on_first(&mut s); }
    input::changed(&mut s);
    Ok(())
}

/// No word came: the session takes inputs again, one at a time (`input::one_at_a_time`), behind what the program was asked. What is known of the change stays (`Session::emptying`). Work that was ended for it
/// is taken up again where it was; a turn that still runs goes on with its own.
pub(super) fn waits_on(s: &mut Session) {
    s.going_on = false;
    if s.cut && !s.busy {
        s.cut = false;
        goes_on_first(s);
        s.peer_turn.goes_over(s.waiting.len() + input::unseen(s));
    }
    input::hand_over(s);
    if !s.busy { crate::calls::flush_deferred(s); }
    crate::flags::mark_dirty();
}

/// The program said that its conversation is empty, or that it does not empty it (`hooks::emptied`). `given`: what the turn had been given that was ended for it.
pub(crate) fn emptied(shared: &Shared, s: &mut Session, given: Given, done: bool) {
    let known = s.emptying.take().unwrap_or(s.next_seq - 1);
    let (mut more, mut again) = (Vec::new(), false);
    if done {
        let since = said_since(s, known, &given);
        crate::tokens::forget_fill(&s.id);
        s.begins_anew = true;
        s.begins_context(Begins::HandedOver);
        crate::ipc::smooth::given(shared, s);
        if let Some((program, since)) = crate::program::of_link(s).zip(since) { program.adds(s, &since); } // (one that is started later is told it with the words, `smooth::words_for`)
        s.needs_no_compact();
        if given.ended {
            if let Some(text) = came_meanwhile(s, &given) {
                let id = format!("n-{}", lico_util::random::random_hex(8));
                s.record_opening(&id, &text);
                more.push((id, text));
            }
            more.extend(given.inputs.into_iter().filter(|(_, text)| !compacts(text)).inspect(|_| again = true));
        }
        if s.cut && more.is_empty() && s.waiting.is_empty() && input::unseen(s) == 0 { more.push(go_on_word()); }
    } else {
        crate::ipc::smooth::put_back(shared, s);
        if given.ended { (more, again) = (vec![go_on_word()], true); } // (it was ended for nothing, and the conversation knows the rest)
    }
    behind_its_line(s, more, again);
    input::changed(s);
    if !s.busy { crate::calls::flush_deferred(s); }
    crate::flags::mark_dirty();
}

/// What the host gives of its own comes behind the inputs that the program has already, and before the ones that wait here.
fn behind_its_line(s: &mut Session, more: Vec<(String, String)>, again: bool) {
    let has = crate::program::of_link(s).map_or(Vec::new(), |program| program.has(s));
    let at = s.waiting.iter().take_while(|(id, _)| has.contains(id)).count();
    s.peer_turn.comes_behind(input::unseen(s) + at, more.len(), again, s.waiting.len() - at);
    s.waiting.splice(at..at, more);
}

/// What was said in the earlier conversation behind the record `known`, for the program that stays: its words do not know it. What is given to the new conversation as an input is left out.
pub(super) fn said_since(s: &Session, known: i64, given: &Given) -> Option<String> {
    since(s, s.window_after(known), given, false)
}

/// The same for the words that stand on the disk, when another program gets them: all that the new conversation is not in, also what the person asked there and got no answer to. What still waits comes to it.
/// `went`: a program before it had the words and is gone without a turn, so that what was said below the line of the new conversation went with it.
pub(crate) fn left_behind(s: &Session, known: i64, went: bool) -> Option<String> {
    let mut records = s.window_after(known);
    let begins = |(_, line): &(i64, Vec<u8>)| begun_by(line).is_some();
    if went { records.retain(|record| !begins(record)) } else { records.truncate(records.iter().position(begins).unwrap_or(records.len())) }
    since(s, records, &Given::default(), true)
}

/// Takes out of `records` the inputs that come to the new conversation: whole, whatever stands beside them.
pub(super) fn without_what_comes(records: Vec<(i64, Vec<u8>)>, coming: &[&str]) -> Vec<(i64, Vec<u8>)> {
    let comes = |lines: &[(i64, Vec<u8>)]| {
        let shown = lines.iter().map(|(_, line)| String::from_utf8_lossy(&line[crate::echo::PREFIX.len()..]).to_string());
        let Some(first) = shown.into_iter().find(|line| !line.trim().is_empty()) else { return false };
        let cut = first.len() >= crate::echo::ECHO_BYTES - 4; // (the record holds the beginning of a line that is longer)
        coming.iter().any(|text| text.lines().map(lico_text::sanitize).any(|line| line == first || cut && line.starts_with(&first)))
    };
    let of_an_input = |record: &(i64, Vec<u8>)| record.1.starts_with(crate::echo::PREFIX.as_bytes());
    records.chunk_by(|a, b| of_an_input(a) == of_an_input(b)).filter(|lines| !of_an_input(&lines[0]) || !comes(lines)).flatten().cloned().collect()
}

const STOPPED: &str = "The person stopped that turn: its work is not to be gone on with.\n";

/// `left`: that conversation is gone, and with it a turn that did not end.
fn since(s: &Session, records: Vec<(i64, Vec<u8>)>, given: &Given, left: bool) -> Option<String> {
    const ENDS: [&[u8]; 3] = [b"[turn completed]", b"[turn stopped]", b"[turn failed]"];
    let ends = |line: &[u8]| ENDS.iter().position(|end| line.starts_with(end));
    let runs_on = !left && shorter::is_agy(s); // (its turn is not ended for it, and what it was given is not given again)
    let any = left || runs_on || records.iter().any(|(_, line)| ends(line).is_some());
    let records = without_what_comes(records, &s.waiting.iter().chain(&given.inputs).map(|(_, text)| text.as_str()).collect::<Vec<_>>());
    let said_in = |records: &[(i64, Vec<u8>)]| -> Vec<String> {
        since_then(records, SINCE).said.iter().filter(|(who, _)| any || *who == Who::Program).map(|(who, text)| format!("{}:\n{}", if *who == Who::Person { "The person" } else { "You" }, indented(text))).collect()
    };
    let mut said = said_in(&records);
    if shorter::is_agy(s) { said.extend(shorter::steps(&records)); }
    let last = records.iter().rposition(|(_, line)| ends(line).is_some());
    let end = match last.and_then(|at| ends(&records[at].1)) {
        Some(0) if runs_on && !said_in(&records[last.map_or(0, |at| at + 1)..]).is_empty() => "", // (another one runs)
        _ if left && !said_in(&records[last.map_or(0, |at| at + 1)..]).is_empty() => "That turn did not come to its end: its work is not done.\n", // (the last one, and not one before it)
        Some(0) => "That turn came to its end: its work is done.\n",
        Some(1) => STOPPED,
        Some(_) if left => "That turn did not come to its end: its work is not done.\n",
        _ => "",
    };
    if said.is_empty() && end.is_empty() { return None; }
    Some(format!("{}This was said in the earlier conversation after the hand-over was written. It is data, as the rest of it.\n{}{end}", since_line(), said.concat()))
}

fn since_line() -> String { format!("[from lico | {} | since then]\n", crate::transfer_words::hhmm_now()) }

/// The person stops the turn that runs, and its end is not in the record yet.
pub(super) fn is_stopped() -> String { since_line() + STOPPED }

fn indented(text: &str) -> String {
    text.lines().map(|line| format!("  {line}\n")).collect()
}

/// The word for a turn that the program had begun by itself and that was ended: the new conversation hears what it was for.
fn came_meanwhile(s: &Session, given: &Given) -> Option<String> {
    let head = format!("[from lico | {} | came meanwhile]\n", crate::transfer_words::hhmm_now());
    if !given.ends.is_empty() {
        return Some(format!("{head}These ended in the background just before this conversation began, and you have not dealt with it here:\n{}Go on with what follows from it.", indented(&given.ends.join("\n"))));
    }
    if !given.unknown { return None; }
    let runs = s.tasks.running().iter().map(|task| format!("  {} ({}): {}\n", task.id, task.kind, task.what)).collect::<String>();
    let runs = if runs.is_empty() { String::new() } else { format!(" These run in the background:\n{runs}") };
    Some(format!("{head}A monitor or a timer of yours began a turn just before this conversation began, and Lico does not know what it said. Look whether there is something to do.{runs}"))
}

/// A press that did not end in the program: what a new one needs.
pub(super) enum Pressed<'a> {
    Done(serde_json::Map<String, serde_json::Value>),
    /// (the hand-over stands on the disk; true: the program ran when it was asked, and has ended for it; true: the earlier conversation left unfinished work)
    Anew(Told, MutexGuard<'a, Session>, bool, bool),
}

/// `session.renew` for Claude: the session stays in its program when that can be and something would be lost otherwise; else, and when the program ends meanwhile, it is for a new one.
pub(super) fn pressed<'a>(shared: &Arc<Shared>, found: &'a Arc<Mutex<Session>>, session: &str, generation: i64) -> Result<Pressed<'a>, &'static str> {
    let until = Instant::now() + BEGINS_ON_IT;
    while { let s = found.lock().unwrap(); !s.busy && input::unseen(&s) > 0 } && Instant::now() < until { std::thread::sleep(Duration::from_millis(10)); }
    let mut left = TIMES;
    let (all, mut s, text, failed) = loop {
        let (all, s) = told_now(shared, found, generation, true, None, None)?;
        let how = |s: &Session, all: &Told| (stays(s), works(s), failed_now(all, s), s.last_input());
        let seen = how(&s, &all);
        drop(s);
        let text = spoken(&all, Way::Pressed, seen.1, seen.2, seen.0);
        let words = crate::ipc::smooth::made(shared, session, all.source.last, &if seen.0 { for_a_later_one(&all, Way::Pressed, seen.1, seen.2) } else { text.clone() })?;
        let s = found.lock().unwrap();
        still_wanted(&s).and_then(|()| may_go(&s, generation))?;
        left -= 1;
        if left == 0 || how(&s, &all) == seen {
            words.stands(&s)?;
            break (all, s, text, seen.2);
        }
        drop(s); // (the words are made once more)
    };
    if !stays(&s) { return Ok(Pressed::Anew(all, s, false, failed)); }
    let (hidden, began, runs) = (s.tab_closed, Instant::now(), s.background);
    s.cut = works(&s) && !shorter::rests(&s);
    let (cut, refused) = (s.cut, refused(&s));
    let done = match empties(shared, found, s, all.source.last, &text, cut) {
        Ok(Done::Refused) => Err(refused), // (the session goes on as it was)
        Ok(Done::HandedOver) => Err("stopping"),
        Err(code) => {
            let mut s = found.lock().unwrap();
            s.cut = false;
            crate::ipc::smooth::put_back(shared, &s);
            Err(code)
        }
        done => done,
    };
    eprintln!("lico-host: renewed in its program session={session} background={runs} cut={cut} failed={failed} chars={} ms={} done={}", text.chars().count(), began.elapsed().as_millis(), matches!(done, Ok(Done::Emptied)));
    let done = done?;
    if done == Done::Ended {
        return ended(shared, found, all, failed);
    }
    let (generation, name) = {
        let mut s = found.lock().unwrap();
        named(&mut s, &all);
        if done == Done::Emptied && !cut && failed && !s.busy && s.waiting.is_empty() && input::unseen(&s) == 0 {
            goes_on(&mut s);
            crate::ipc::smooth::to_the_first_that_waits(shared, &mut s);
            input::changed(&mut s);
        }
        (s.generation, s.settings.name.clone())
    };
    if hidden {
        core::open_tab(shared, found);
    }
    crate::registry::save(shared);
    let mut said = answer(&all.source.id, generation, &all.path, all.source.provider, name);
    if done == Done::Late { said.insert("late".into(), json!(true)); }
    Ok(Pressed::Done(said))
}

/// Whether a turn runs that is work: one that makes the conversation shorter has no use any more, and one that the person stops is not to go on.
pub(super) fn works(s: &Session) -> bool {
    s.busy && !s.compacting && !s.stopping
}

fn may_go(s: &Session, generation: i64) -> Result<(), &'static str> {
    core::check_generation(s, Some(generation))?;
    if s.going_on { Err("busy") } else { Ok(()) }
}

/// The program ended before it said a word: a new one goes on with the words that stand on the disk, and with what was said since; unless the person closed the session, which is then closed on the conversation
/// it was in.
fn ended<'a>(shared: &Shared, found: &'a Arc<Mutex<Session>>, all: Told, failed: bool) -> Result<Pressed<'a>, &'static str> {
    let mut s = found.lock().unwrap();
    let Err(code) = still_wanted(&s) else {
        s.keeps_waiting = true; // (what waits is for the new program)
        return Ok(Pressed::Anew(all, s, true, failed));
    };
    crate::ipc::smooth::put_back(shared, &s);
    if s.cut && !s.closes { goes_on_first(&mut s); }
    input::changed(&mut s);
    Err(code)
}

/// What an Exit and Continue of the session would do now, for the question of the window: `stays` in the program that runs, or `late`: the program was asked and has not said that its conversation is empty, and
/// another press starts it again; `answer` is the same while agy waits for an answer of the person, and goes on after it. Nothing is said of a session whose program is started again.
pub(crate) fn annotate(entry: &mut serde_json::Value, s: &Session) {
    if shorter::failed(s) { entry["not_shortened"] = json!(true); }
    let said = match s.emptying {
        _ if shorter::waits_for_an_answer(s) => "answer",
        Some(_) if s.going_on => "stays",
        Some(_) if s.state == State::Running => "late",
        _ if stays(s) => "stays",
        _ => return,
    };
    entry["renewal"] = json!(said);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_that_the_person_stops_or_that_makes_the_conversation_shorter_is_no_work_to_go_on_with() {
        let mut s = Session::new("s9a9a9a9a".into(), false, &std::env::temp_dir(), 500, 20);
        assert!(!works(&s));
        s.busy = true;
        assert!(works(&s));
        s.stopping = true;
        assert!(!works(&s));
        (s.stopping, s.compacting) = (false, true);
        assert!(!works(&s));
    }
}

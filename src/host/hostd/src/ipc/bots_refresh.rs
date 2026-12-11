//! The pinned Bot's listener of slash commands, and `bot.refresh` (M25-P28c-3): the Bot is asked to bring its own note up to date.
//!
//! `heard` is called by `input::send` after a person's text was sent to a program, and it only looks: a text that begins with `/name` (`slash::command`) in a session whose folder is a pinned Bot's folder or
//! is inside it makes an ask for that Bot, unless the session is the Bot's own, the Bot is closed, or it was asked within the last ten minutes. The ask is not sent from there (the person's input is never held
//! back by it): it waits in `slash`, and the host's tick (`deliver_later`, once a second, with the keep-alive of the Bots) sends it as a notice of the host (`Origin::Host`, like the other notices) when the
//! program of the Bot is running and idle, and drops it if that does not happen within two minutes (and then the Bot's turn is free again). `bot.refresh` is the same ask made by the person's own word, with the same
//! spacing; it answers with `asked` false and the seconds to wait when the Bot was asked lately. The Bot only reads the folder and the sessions of it; what it writes is its own note. This file is a part of the
//! `ipc` module, as `bots_ops` is, so that the cycle of the hubs does not grow.

use serde_json::json;
use std::path::Path;
use std::sync::Arc;

use super::bots_ops::state_dir;
use super::bots_read::within;
use lico_bots::bots;
use crate::core::{self, Reply, Shared};
use crate::session::{obj, Origin, State};
use crate::slash::{self, Ask, Why};

/// A person's text reached the program of `session` (`input::send` calls this once the text was sent, for a person's text only). It changes nothing of the text and returns nothing: a command that is heard
/// makes an ask for each Bot whose folder holds the folder of the session (a Bot is never asked about its own session, and not more than once in ten minutes).
pub(crate) fn heard(shared: &Shared, session: &str, text: &str) {
    let Some(name) = slash::command(text) else { return };
    let Ok(state) = state_dir(shared) else { return };
    let Some(found) = core::find(shared, session) else { return };
    let (folder, program) = {
        let s = found.lock().unwrap();
        (s.settings.cwd.clone(), s.provider)
    };
    let Some(folder) = folder else { return };
    let Ok(all) = bots::load(state) else { return };
    let (pace, now) = (slash::pace(), slash::now_ms());
    for bot in all.iter().filter(|b| b.session != session && !b.paused && within(&b.dir, &folder)) {
        if slash::take_turn(&bot.id, now, pace.spacing_ms).is_ok() {
            let text = slash::ask_text(&crate::transfer::hhmm_now(), &Why::Command { name, session, program, folder: &folder });
            slash::queue(Ask { bot: bot.id.clone(), session: bot.session.clone(), text, since: now });
        }
    }
}

/// `bot.refresh`: ask the Bot now to bring its note up to date, for the person's own programs (`lico bot refresh`). `asked` is true when the ask was made (the Bot gets it as soon as its program is idle) and
/// false when the Bot was asked less than ten minutes ago, with `wait` the seconds until it may be asked again. A Bot that the person closed has no program to ask: `session_disconnected`.
pub(super) fn refresh(shared: &Arc<Shared>, address: &str) -> Reply {
    ask_by_hand(state_dir(shared)?, address, slash::now_ms(), slash::pace().spacing_ms)
}

/// The ask by the person's own word, for the Bots recorded in `state`, at `now` (milliseconds) with `spacing` between two asks of a Bot. The host's validator turns away an address that is no address before
/// this is reached; the check is here too, so that this function means the same wherever it is called from.
fn ask_by_hand(state: &Path, address: &str, now: u64, spacing: u64) -> Reply {
    let id = bots::parse_memory_address(address).ok_or("bad_request")?;
    let bot = bots::load(state).map_err(|_| "settings_failed")?.into_iter().find(|b| b.id == id).ok_or("unknown_bot")?;
    if bot.paused {
        return Err("session_disconnected");
    }
    let wait = match slash::take_turn(&bot.id, now, spacing) {
        Err(left) => Some(slash::seconds(left)),
        Ok(()) => {
            let text = slash::ask_text(&crate::transfer::hhmm_now(), &Why::ByHand);
            slash::queue(Ask { bot: bot.id.clone(), session: bot.session.clone(), text, since: now });
            None
        }
    };
    Ok(obj(json!({"bot": bot.id, "address": bot.address(), "asked": wait.is_none(), "wait": wait.unwrap_or(0)})))
}

/// Where the program of a Bot stands for an ask that waits.
#[derive(Debug, PartialEq)]
enum Ready {
    Now,
    Later,
    Never(&'static str),
}

/// A program that is running, idle and not waiting for the person's answer is asked now; one that is at work, waits for an answer or is being brought back is asked later; one that has ended is never asked.
fn stand(state: State, busy: bool, waits_for_an_answer: bool) -> Ready {
    match state {
        State::Exited => Ready::Never("the program has ended"),
        State::Running if !busy && !waits_for_an_answer => Ready::Now,
        State::Running | State::Disconnected => Ready::Later,
    }
}

/// Whether the session of the ask is still run by the Bot that was asked, and the person has not closed that Bot.
fn still_asked(state: &Path, ask: &Ask) -> bool {
    matches!(bots::of_session(state, &ask.session), Some(bot) if bot.id == ask.bot && !bot.paused)
}

fn ready(shared: &Shared, ask: &Ask) -> Ready {
    let Ok(state) = state_dir(shared) else { return Ready::Never("no state folder") };
    if !still_asked(state, ask) {
        return Ready::Never("the Bot is gone or closed");
    }
    let Some(found) = core::find(shared, &ask.session) else { return Ready::Never("no such session") };
    let s = found.lock().unwrap();
    stand(s.state, s.busy, !s.approvals.is_empty())
}

/// Called about once a second by the host (with the keep-alive of the Bots): sends the asks whose Bot is idle now, and drops the ones that cannot be sent (the Bot is gone, closed or ended, or it was not idle
/// within the patience of the ask), which frees the Bot's turn. An ask is sent once: a refusal of the program's own is a line on standard error.
pub(super) fn deliver_later(shared: &Arc<Shared>) {
    let asks = slash::waiting();
    if asks.is_empty() {
        return;
    }
    let (pace, now) = (slash::pace(), slash::now_ms());
    for ask in asks {
        let dropped = |cause: &str| {
            if slash::settle(&ask.bot) {
                slash::give_back(&ask.bot);
                eprintln!("lico-host: note update dropped bot={} cause={cause}", ask.bot);
            }
        };
        match ready(shared, &ask) {
            Ready::Never(cause) => dropped(cause),
            Ready::Later if now.saturating_sub(ask.since) > pace.patience_ms => dropped("the program was not idle in time"),
            Ready::Later => {}
            Ready::Now => {
                if slash::settle(&ask.bot) {
                    if let Err(code) = crate::input::send(shared, &ask.session, None, &format!("note-{}", lico_util::random::random_hex(8)), &ask.text, Origin::Host, None) {
                        slash::give_back(&ask.bot);
                        eprintln!("lico-host: note update dropped bot={} cause={code}", ask.bot);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    fn valid(request: Value) -> bool {
        super::super::valid_request("bot.refresh", request.as_object().unwrap())
    }

    #[test]
    fn an_ask_goes_to_a_program_that_is_idle_and_waits_for_one_that_works_or_waits_for_an_answer() {
        use super::{stand, Ready};
        use crate::session::State;
        assert_eq!(stand(State::Running, false, false), Ready::Now);
        assert_eq!(stand(State::Running, true, false), Ready::Later, "a turn is running");
        assert_eq!(stand(State::Running, false, true), Ready::Later, "the person has not answered a request of the program");
        assert_eq!(stand(State::Running, true, true), Ready::Later);
        assert_eq!(stand(State::Disconnected, false, false), Ready::Later, "the program is being brought back");
        assert_eq!(stand(State::Exited, false, false), Ready::Never("the program has ended"));
        assert_eq!(stand(State::Exited, true, true), Ready::Never("the program has ended"));
    }

    #[test]
    fn an_ask_is_for_the_bot_that_was_asked_and_for_no_other_and_not_for_one_that_was_closed_or_let_go() {
        use super::{still_asked, Ask};
        use lico_bots::bots;
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let state = std::env::temp_dir().join(format!("lico-refresh-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&state).unwrap();
        let bot = bots::Bot { id: "000000000001".into(), dir: "/work/a".into(), session: "s0000000000000001".into(), program: "claude".into(), created_at: 1, paused: false, origin: None, pinned_at: 1, former: Vec::new() };
        bots::add(&state, bot.clone()).unwrap();
        let ask = Ask { bot: bot.id.clone(), session: bot.session.clone(), text: String::new(), since: 0 };
        assert!(still_asked(&state, &ask));
        assert!(!still_asked(&state, &Ask { bot: "00000000000f".into(), ..ask.clone() }), "the session is a Bot's, but another Bot's");
        assert!(!still_asked(&state, &Ask { session: "s00000000000000ff".into(), ..ask.clone() }), "no Bot runs in that session");
        bots::set_paused(&state, &bot.session, true);
        assert!(!still_asked(&state, &ask), "the person closed it");
        bots::set_paused(&state, &bot.session, false);
        assert!(still_asked(&state, &ask), "and brought it back");
        bots::remove(&state, &bot.id).unwrap();
        assert!(!still_asked(&state, &ask), "let go");
    }

    #[test]
    fn the_person_asks_a_bot_by_its_address_and_is_told_why_not_when_it_cannot_be_asked_or_how_long_to_wait() {
        use super::ask_by_hand;
        use crate::slash;
        use lico_bots::bots;
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let state = std::env::temp_dir().join(format!("lico-by-hand-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&state).unwrap();
        let open = bots::Bot { id: "00000000b001".into(), dir: "/work/a".into(), session: "s0000000000000b01".into(), program: "claude".into(), created_at: 1, paused: false, origin: None, pinned_at: 1, former: Vec::new() };
        let other = bots::Bot { id: "00000000b002".into(), dir: "/work/b".into(), session: "s0000000000000b02".into(), ..open.clone() };
        bots::add(&state, open.clone()).unwrap();
        bots::add(&state, other.clone()).unwrap();
        bots::set_paused(&state, &other.session, true);
        let waiting = |id: &str| slash::waiting().into_iter().filter(|a| a.bot == id).collect::<Vec<_>>();

        // an address that is no address, a good address of no Bot, and a Bot the person closed: each has its own word, and nothing is asked
        for bad in ["", "nonsense", "lico://bot/ABCDEF123456", "lico://bot/00000000b00", "lico://bot/00000000b001/other"] {
            assert_eq!(ask_by_hand(&state, bad, 1_000, 600_000).unwrap_err(), "bad_request", "{bad:?}");
        }
        assert_eq!(ask_by_hand(&state, "lico://bot/00000000b0ff", 1_000, 600_000).unwrap_err(), "unknown_bot");
        assert_eq!(ask_by_hand(&state, "00000000b002", 1_000, 600_000).unwrap_err(), "session_disconnected");
        assert!(waiting("00000000b001").is_empty() && waiting("00000000b002").is_empty());

        // the first ask is made, with the words of the person's own ask, for the session of the Bot, at the time it was made; one more in the spacing is told how many whole seconds to wait, rounded up, and is not made
        let first = ask_by_hand(&state, "00000000b001", 1_000, 600_000).unwrap();
        assert_eq!((first["asked"].as_bool(), first["wait"].as_u64(), first["bot"].as_str(), first["address"].as_str()), (Some(true), Some(0), Some("00000000b001"), Some("lico://bot/00000000b001")));
        let queued = waiting("00000000b001");
        assert_eq!(queued.len(), 1);
        assert_eq!((queued[0].session.as_str(), queued[0].since), ("s0000000000000b01", 1_000));
        assert!(queued[0].text.contains("(lico bot refresh)"), "{}", queued[0].text);
        let late = ask_by_hand(&state, "lico://bot/00000000b001/memory", 60_001, 600_000).unwrap();
        assert_eq!((late["asked"].as_bool(), late["wait"].as_u64()), (Some(false), Some(541)), "540,999 ms are left");
        assert_eq!(waiting("00000000b001"), queued, "the ask that waits is as it was");

        // at the end of the spacing the Bot may be asked again
        let again = ask_by_hand(&state, "lico://bot/00000000b001", 601_000, 600_000).unwrap();
        assert_eq!(again["asked"].as_bool(), Some(true));
        slash::settle("00000000b001");
        slash::give_back("00000000b001");
        std::fs::remove_dir_all(&state).ok();
    }

    #[test]
    fn a_refresh_names_one_bot_by_a_good_address_and_takes_no_other_field() {
        for good in ["lico://bot/0123456789ab", "lico://bot/0123456789ab/memory", "0123456789ab"] {
            assert!(valid(json!({"op": "bot.refresh", "bot": good})), "{good}");
        }
        assert!(valid(json!({"op": "bot.refresh", "bot": "0123456789ab", "v": 1, "id": "r1"})), "the fields every request may carry");
        let bad = [
            json!({"op": "bot.refresh"}),
            json!({"op": "bot.refresh", "bot": 5}),
            json!({"op": "bot.refresh", "bot": ""}),
            json!({"op": "bot.refresh", "bot": "lico://bot/0123456789AB"}),
            json!({"op": "bot.refresh", "bot": "0123456789a"}),
            json!({"op": "bot.refresh", "bot": "0123456789ab", "previous": true}),
            json!({"op": "bot.refresh", "bot": "0123456789ab", "more": 1}),
        ];
        for request in bad {
            assert!(!valid(request.clone()), "{request}");
        }
    }
}

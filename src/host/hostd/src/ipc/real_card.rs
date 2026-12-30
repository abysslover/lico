//! The person's yes to the control of their own screen, asked as a card of the Dashboard (M31-P07x, the owner's words of 2026-12-26: only a decision of the Dashboard is theirs to see, and their screen
//! is the one thing an agent asks for). A session works on its own hidden screen; what cannot be done there is asked here with the reason. The card belongs to the project of the session, as the cards of
//! the tool `decision` do; a session without a project is asked about on its row, as before.
//!
//! Which cards are such a question is known here and nowhere else (`Asked`, kept in `screen_questions.json` of the state folder so that a yes counts after a new version too): a card an agent wrote itself
//! never opens the screen, whatever it says. One yes gives the control once: a note written to it later, or a look at it after the person ended the control, gives nothing.

use std::io::Write;
use lico_os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};

use lico_board::cards::Ask;
use lico_board::Error;
use serde_json::{json, Value};

use super::session_move::state_dir;
use super::decisions::{folder_of, lineage_of};
use crate::core::Shared;
use crate::session::Origin;

const YES: &str = "Y";
const TITLE: &str = "May this session use your own screen, mouse and keyboard for 15 minutes?";
const FILE: &str = "screen_questions.json";
/// The most questions kept: the newest of each session.
const MOST: usize = 64;

/// A question that was asked: where its card is, who asked, and whether the answer that stands is a yes that gave the control.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    project: String,
    card: i64,
    made: i64, // when the card was made: a board that was set aside numbers its cards from 1 again
    session: String,
    given: bool,
}

/// One reader or writer of the file at a time.
static CARDS: Mutex<()> = Mutex::new(());

fn read(state: &Path) -> Vec<Asked> {
    let file: Value = std::fs::read(state.join(FILE)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    let one = |v: &Value| Some(Asked { project: v["project"].as_str()?.into(), card: v["card"].as_i64()?, made: v["made"].as_i64()?, session: v["session"].as_str()?.into(), given: v["given"].as_bool()? });
    file.as_array().into_iter().flatten().filter_map(one).collect()
}

fn write(state: &Path, all: &[Asked]) {
    let said: Vec<Value> = all.iter().skip(all.len().saturating_sub(MOST)).map(|a| json!({"project": a.project, "card": a.card, "made": a.made, "session": a.session, "given": a.given})).collect();
    let next = state.join(format!("{FILE}.tmp"));
    let written = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&next).and_then(|mut out| out.write_all(json!(said).to_string().as_bytes())).and_then(|()| std::fs::rename(&next, state.join(FILE)));
    if let Err(e) = written {
        eprintln!("lico-host: {FILE} is not kept: {e}: a yes to a card for the screen gives nothing");
    }
}

/// Asks the person with a card: its number and whether it was there already. `None`: the session has no project.
pub(crate) fn ask(shared: &Shared, caller: &str, why: &str) -> Option<Result<(i64, bool), String>> {
    let folder = folder_of(shared, caller)?;
    Some(ask_in(shared, caller, &folder, why).map_err(|e| format!("{}: the person could not be asked", e.code())))
}

fn ask_in(shared: &Shared, caller: &str, folder: &str, why: &str) -> Result<(i64, bool), Error> {
    let state = state_dir(shared).map_err(Error::Refused)?;
    let project = lico_board::project::for_folder(state, Path::new(folder))?;
    let lineage = lineage_of(caller);
    let options = json!([
        {"id": YES, "text": "Allow for 15 minutes", "pro": "What cannot be done on the hidden screen gets done.", "con": "The mouse and the keyboard move by themselves; Ctrl+Alt+Esc or Stop now ends it at once."},
        {"id": "N", "text": "Do not allow", "pro": "Your own work is not disturbed.", "con": "The session goes on without it, or tells you what it cannot do."},
    ])
    .to_string();
    let _one = CARDS.lock().unwrap();
    let mut asked = read(state);
    lico_board::boards_for(state).with(&project.id, |board| {
        let open = board.cards_of(Some(&lineage), Some("open"), 50)?;
        let same = |a: &Asked| a.project == project.id && a.session == caller && open.iter().any(|c| (c.id, c.created_at) == (a.card, a.made) && c.body == why);
        if let Some(there) = asked.iter().find(|a| same(a)) {
            return Ok((there.card, true));
        }
        for old in open.iter().filter(|c| c.title == TITLE) {
            board.withdraw_own(old.id, &lineage)?; // it was asked with another reason: a yes is to the reason the person read
        }
        let (card, _) = board.ask(&Ask {
            title: TITLE,
            body: why,
            options: &options,
            recommendation: "N. unless the reason above needs your own screen",
            if_undecided: "Your screen is not touched.",
            not_approved: "",
            asker: &lineage,
            req: "",
        })?;
        asked.retain(|a| a.session != caller);
        asked.push(Asked { project: project.id.clone(), card: card.id, made: card.created_at, session: caller.to_string(), given: false });
        write(state, &asked);
        Ok((card.id, false))
    })
}

/// The person answered a card, or changed the answer: when it is one of these questions the first yes gives the control now, and any other answer ends it. The session is told the answer as of every
/// card, and is told here when a yes could not be carried out.
pub(crate) fn answered(shared: &Arc<Shared>, project: &str, card: i64, option: &str) {
    let Ok(state) = state_dir(shared) else { return };
    let caller = {
        let _one = CARDS.lock().unwrap();
        let mut asked = read(state);
        let Some(at) = asked.iter().position(|a| a.project == project && a.card == card) else { return };
        let there = lico_board::boards_for(state).with(project, |board| board.card_get(card));
        if !there.is_ok_and(|c| c.created_at == asked[at].made && c.title == TITLE && c.asker == lineage_of(&asked[at].session)) {
            asked.remove(at); // another card has the number now
            write(state, &asked);
            return;
        }
        let was = std::mem::replace(&mut asked[at].given, option == YES);
        let caller = asked[at].session.clone();
        write(state, &asked);
        if option == YES && was {
            return;
        }
        caller
    };
    if option != YES {
        crate::computer::real::revoke(&caller);
    } else if let Err(why) = crate::screen_tools_host::perform_computer(shared, &caller) {
        let text = format!("[from lico | {} | screen]\nThe person allowed the control of their own screen, and it could not be given: {why}. Nothing was controlled. If you still need it, ask again with `computer`.", crate::transfer_words::hhmm_now());
        if let Err(code) = crate::input::send(shared, &caller, None, &format!("n-{}", lico_util::random::random_hex(8)), &text, Origin::Host, None) {
            eprintln!("lico-host: the control of the screen was allowed and not given session={caller}: {why}; it could not be told: {code}");
        }
    }
}

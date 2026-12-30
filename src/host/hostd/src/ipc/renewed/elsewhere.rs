//! `session.renew` with another program (M33-P09): the conversation goes on in a new session of that program, which takes the place of the earlier one.

use super::*;

/// The line of a session that was closed: no line of the conversation that goes on elsewhere.
const CLOSED: &[u8] = b"[session closed]";

/// The record of `source`, each line with the time it was written, and the number of the last one; nothing when it cannot be read (the hand-over names the file that holds it).
fn lines_above(shared: &Shared, source: &Source) -> (Vec<(Vec<u8>, Option<u64>)>, i64) {
    let Ok((records, first)) = read_records(source) else { return (Vec::new(), source.last) };
    let last = records.last().map_or(source.last, |(seq, _)| *seq);
    let (runs, approx) = times_of(shared, &source.id, first, source.last).unwrap_or_default();
    let mut times: Vec<(i64, u64)> = runs.into_iter().chain(approx).collect();
    times.sort_unstable();
    (records.into_iter().map(|(seq, line)| (line, times[..times.partition_point(|t| t.0 <= seq)].last().map(|t| t.1))).collect(), last)
}

/// A new session of `kind` takes the place of this one, which is ended when the program of the new one is there. Until then nobody is told of the new one (`core::keep_aside`), and this one is the session: it
/// takes what is written, and a close or a deletion of it ends the change. Whatever fails before that leaves it as it was. What waits for it, what it owes, what it was promised and what it asked the person
/// is the new one's from the step on in which the one stands where the other stood (M36-P01).
pub(super) fn elsewhere(shared: &Arc<Shared>, session: &str, generation: i64, kind: &str, target: Settings) -> Reply {
    elsewhere_in(shared, session, generation, kind, target, None)
}

/// Pre-flight check that a local session's existing `cwd` still exists before writing handoff files or bumping `generation`.
pub(in crate::ipc) fn preflight_cwd(shared: &Shared, found: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
    let needs_check = {
        let s = found.lock().unwrap();
        s.settings.cwd.is_some() && !super::super::session_move::is_remote(shared, &s)
    };
    if needs_check {
        crate::folders::working_dir(shared, found)?;
    }
    Ok(())
}

pub(super) fn elsewhere_in(shared: &Arc<Shared>, session: &str, generation: i64, kind: &str, target: Settings, new_cwd: Option<String>) -> Reply {
    let found = core::find(shared, session).ok_or("unknown_session")?;
    let mut chosen = target;
    if kind == "local" && chosen.target.is_none() {
        let s = found.lock().unwrap();
        if s.provider != "local" {
            return Err("bad_request"); // which server and which model is the person's to say
        }
        (chosen.target, chosen.model, chosen.effort) = (s.settings.target.clone(), s.settings.model.clone(), s.settings.effort.clone());
    }
    if new_cwd.is_none() {
        preflight_cwd(shared, &found)?;
    }
    let (seen, line, ran_at_first) = { let s = found.lock().unwrap(); (s.last_input(), s.next_seq, s.state == State::Running) };
    let first = told_in(shared, session, false, new_cwd.as_deref())?;
    if let Some(target) = chosen.target.as_mut().filter(|_| first.source.provider != "local") {
        target.pane_host = lico_driver::PaneHost::Local; // the folder is of this computer, wherever the model runs
    }
    let chosen_target = chosen.target.clone();
    chosen.for_another = true;
    (chosen.cwd, chosen.name) = (new_cwd.clone().or_else(|| first.source.folder.clone()), first.name.clone());
    let made = crate::new_session::session_create(shared, kind, 0, 0, shared.cfg.payload, None, first.source.mode, chosen)?;
    let new = made.get("session").and_then(|v| v.as_str()).ok_or("busy")?.to_string();
    let begun = core::find(shared, &new).ok_or("unknown_session")?;
    let undo = |code: &'static str| {
        let generation = begun.lock().unwrap().generation as i64;
        let _ = core::session_purge(shared, &new, generation);
        code
    };
    let name = begun.lock().unwrap().settings.name.clone();
    opens_up(&begun, OPEN_WAIT, &|| still_wanted(&found.lock().unwrap())).map_err(undo)?;
    let first = (found.lock().unwrap().next_seq == line).then_some((first, seen)); // (a turn that runs went on while the program came)
    let (Told { source, name: _, mut end, path, held, mut documents, tasks, swarm, swarm_works, unfinished }, mut s) = told_now(shared, &found, generation, false, new_cwd.as_deref(), first).map_err(undo)?;
    let (goal, ran) = (s.offered.said.goal.clone(), s.state == State::Running);
    let failed = unfinished_since(unfinished, &s.window_after(source.last)).any() || s.account_issue.is_some() || swarm_works && !ran;
    if !ran && !ran_at_first && !s.keeps_waiting {
        s.drop_waiting(); // (as in every start of a session that was closed)
    }
    without_what_waits(&s, &mut end);
    (s.cut, s.going_on) = (in_place::works(&s) || swarm_works && ran, true); // what is said to it from now on waits, and goes to the new one
    let cut = s.cut || goal.as_ref().is_some_and(|goal| goal.active());
    if ran {
        crate::lifecycle::end_program(&mut s); // at the moment it was read last: nothing it does after that is lost
        s.append(CLOSED.to_vec());
    }
    s.keeps_replies(); // (they are in the registry from here on, and stand above the line with the rest)
    drop(s);
    let mut record = path.to_str();
    if let Some(target) = &chosen_target {
        let room = match target.context_tokens as usize {
            0 => LOCAL_UNKNOWN,
            holds => (holds / 2).min(LOCAL_CHARS),
        };
        end.fit(room);
        documents.retain(|(_, beginning)| room >= LOCAL_UNKNOWN && beginning.is_some());
        record = None; // it opens no file
    }
    let label = name.as_deref().unwrap_or(&source.label);
    let text = words(&crate::transfer_words::hhmm_now(), &Handoff { name: label, provider: source.provider, moved: Some(kind), folder: source.folder.as_deref(), held, documents: &documents, record, cut, failed, tasks: &[], ended: &tasks, goal: goal.as_ref().map(|goal| (goal.whole.as_str(), goal.active())), swarm: swarm.as_ref().filter(|_| kind != "local"), way: Way::Press, same: false, lost: false }, &end);
    let (above, last) = lines_above(shared, source_of(shared, &source.id).as_ref().unwrap_or(&source));
    {
        let mut s = begun.lock().unwrap();
        for (line, at) in above.into_iter().filter(|(line, _)| line != CLOSED) {
            s.append_at(line, at); // the earlier conversation stands above the line, as in a session that goes on in the same program (M33-P34)
        }
    }
    let told = (format!("c-{}", lico_util::random::random_hex(8)), text);
    if let Err(code) = takes_its_place(shared, &found, &begun, last, told) {
        {
            let mut s = found.lock().unwrap(); // this one is closed on its conversation, by the person or with everything it holds for its next start
            if s.cut { goes_on_first(&mut s); }
            crate::input::changed(&mut s);
        }
        return Err(undo(code));
    }
    super::super::decisions::hand_over(shared, &source.id, &new);
    crate::call_room::goes_on_in(shared, &source.id, &new);
    crate::agent_answers::go_along(shared, &source.id, &new);
    let (now, name) = {
        let mut s = begun.lock().unwrap();
        s.closes = false; // (closed in this very moment: it has no program, and all of it is for its next start)
        crate::input::changed(&mut s);
        (s.generation, s.settings.name.clone())
    };
    crate::registry::save(shared);
    eprintln!("lico-host: renewed from={} to={new} program={kind} sayings={} held={}", source.id, end.said.len(), held.unwrap_or(0));
    lico_util::heap::trim_heap();
    Ok(answer(&new, now, &path, kind, name))
}

/// The one step in which `begun` becomes the session that goes on: it stands in the list where `found` stood, and has all that `found` held behind the words of the hand-over (`told`). A host that ends before
/// it has the one, a host that ends after it the other. Refused when the person closed or deleted `found` meanwhile, or when the next build of the host has begun to write down what the sessions are.
fn takes_its_place(shared: &Shared, found: &Arc<Mutex<Session>>, begun: &Arc<Mutex<Session>>, last: i64, told: (String, String)) -> Result<(), &'static str> {
    let mut list = shared.sessions.write().unwrap(); // (the list first, then the sessions: the order of locks everywhere)
    let (mut new, mut old) = (begun.lock().unwrap(), found.lock().unwrap());
    still_wanted(&old)?;
    if crate::renew::OVER.load(Ordering::SeqCst) {
        return Err("stopping");
    }
    let at = list.iter().position(|one| Arc::ptr_eq(one, found)).ok_or("unknown_session")?;
    list.insert(at, begun.clone());
    core::aside_no_more(begun);
    let holds = old.gives_all();
    (old.cut, old.going_on, old.keeps_waiting, old.tab_closed) = (false, false, false, true);
    let from = Earlier { provider: old.provider.to_string(), account: old.account.clone(), conversation: old.codex_thread.clone().unwrap_or_else(|| old.id.clone()) };
    let (since, from, contexts, title, named) = (old.window_after(last), old.earlier.iter().cloned().chain([from]).collect(), old.contexts(), old.auto_title.clone(), old.settings.name.clone());
    drop((old, list)); // (what is asked about the new one from here on waits for its lock)
    new.made_for_it = false;
    new.went_on_from_all(from);
    new.counts_on_from(contexts);
    new.auto_title = new.auto_title.take().or(title);
    if named.is_some() {
        new.settings.name = named; // (it may have been renamed while the program came)
    }
    for (_, line) in since.into_iter().filter(|(_, line)| line != CLOSED) {
        new.append(line);
    }
    new.begins_context(Begins::HandedOver);
    new.takes_all(holds);
    new.told = Some(told);
    opens(shared, &mut new); // (it stands before all that waits, also for a host that ends now)
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Origin;
    use crate::test_shared::{world, World, ONE, TWO};

    const NEW: &str = "s00000000000be901";

    /// The first session at the moment its program was ended for the change, with an input that waits, and the new one beside the list.
    fn about_to(w: &World) -> (Arc<Mutex<Session>>, Arc<Mutex<Session>>) {
        w.with(ONE, |s| {
            (s.provider, s.codex_thread, s.state, s.renewing, s.going_on) = ("codex", Some("before".into()), State::Disconnected, true, true);
            s.record_input("r1", "written meanwhile", Origin::Person, 5);
            s.wait("r1", "written meanwhile".into());
        });
        let begun = Arc::new(Mutex::new(Session::new(NEW.into(), false, &w.shared.cfg.log_dir, 100, 100)));
        {
            let mut s = begun.lock().unwrap();
            (s.provider, s.codex_thread, s.state, s.going_on, s.made_for_it) = ("claude", Some("new".into()), State::Running, true, true);
        }
        core::keep_aside(begun.clone());
        (core::find(&w.shared, ONE).unwrap(), begun)
    }

    fn list(w: &World) -> Vec<String> {
        w.shared.sessions.read().unwrap().iter().map(|s| s.lock().unwrap().id.clone()).collect()
    }

    #[test]
    fn what_the_person_ended_in_the_last_moment_is_not_taken_over_and_holds_what_it_held() {
        for (ends, code) in [((|s| s.closes = true) as fn(&mut Session), "session_disconnected"), (|s| s.purged = true, "unknown_session")] {
            let w = world(&[ONE, TWO]);
            let (found, begun) = about_to(&w);
            ends(&mut found.lock().unwrap());
            assert_eq!(takes_its_place(&w.shared, &found, &begun, -1, ("c-1".into(), "the hand-over".into())).unwrap_err(), code);
            assert_eq!(list(&w), [ONE, TWO]);
            assert!(found.lock().unwrap().waiting.len() == 1 && begun.lock().unwrap().waiting.is_empty());
            core::aside_no_more(&begun);
        }
    }

    #[test]
    fn it_stands_where_the_other_stood_and_a_host_that_ends_just_then_has_the_hand_over_before_what_waited() {
        let w = world(&[TWO, ONE]);
        let (found, begun) = about_to(&w);
        (begun.lock().unwrap().settings.name, found.lock().unwrap().settings.name) = (Some("of the press".into()), Some("renamed meanwhile".into()));
        takes_its_place(&w.shared, &found, &begun, -1, ("c-1".into(), "the hand-over".into())).unwrap();
        assert_eq!(list(&w), [TWO, NEW, ONE]);
        assert_eq!(begun.lock().unwrap().settings.name.as_deref(), Some("renamed meanwhile"));
        assert!(found.lock().unwrap().waiting.is_empty() && !begun.lock().unwrap().made_for_it);
        crate::registry::save(&w.shared); // (as the tick of the host does at any moment)
        let accounts = crate::accounts::Accounts::load(&w.shared.cfg.accounts_dir).unwrap();
        let kept = crate::registry::load(&w.shared.cfg.registry_dir, &accounts).unwrap();
        let of = |id: &str| kept.iter().find(|entry| entry.session == id).unwrap();
        let new = of(NEW);
        assert_eq!(new.waiting.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>(), ["the hand-over", "written meanwhile"]);
        assert!(new.keeps_waiting && new.provider_session.as_deref() == Some("new") && new.earlier.iter().any(|e| e.conversation == "before"));
        assert!(of(ONE).waiting.is_empty() && of(ONE).provider_session.as_deref() == Some("before"));
    }
}

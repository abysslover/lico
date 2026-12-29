//! M33-P51: a session is called what the agent that asked for it said and nothing more, and a name that a session has already means that session.

use super::*;

/// `id` as a session of that program, name and folder, in that state.
fn put(w: &World, id: &str, kind: &'static str, name: &str, folder: Option<&str>, state: State) {
    w.with(id, |s| {
        (s.provider, s.state) = (kind, state);
        (s.settings.name, s.settings.cwd) = (Some(name.into()), folder.map(Into::into));
    });
}

/// What the call answers, and the sessions that were opened again (`Some`, with whether in an empty context) or made (`None`).
fn asked(w: &World, kind: &str, name: &str, prompt: &str) -> (Result<String, String>, Vec<Option<(String, bool)>>) {
    let seen = Mutex::new(Vec::new());
    let got = perform_with(&w.shared, ONE, &encode_target(kind, "folder", name), prompt, &|spec| {
        assert!(spec.again.as_ref().is_none_or(|again| again.work == prompt), "it is given what the caller wrote");
        seen.lock().unwrap().push(spec.again.as_ref().map(|again| (again.session.clone(), again.anew)));
        spec.again.as_ref().map(|again| again.session.clone()).ok_or("host_failed") // (what is made is of no interest here)
    });
    (got, seen.into_inner().unwrap())
}

#[test]
fn the_new_session_is_called_exactly_what_the_agent_said_and_who_made_it_is_kept_beside_the_name() {
    let w = room();
    w.with(ONE, |s| s.settings.name = Some("w".repeat(60)));
    let (seen, inbox) = (Mutex::default(), Mutex::default());
    let long = "n".repeat(NAME_CHARS);
    let got = perform_with(&w.shared, ONE, &long, "p", &starter(&w, NEW, &seen, &inbox)).unwrap();
    assert!(got.starts_with(&format!("created session {NEW} '{long}' in ")) && !got.contains("made by"), "{got}");
    assert_eq!(w.with(NEW, |s| (s.settings.name.clone(), s.made_by.clone())), (Some(long), Some(ONE.to_string())));
    let got = perform_with(&w.shared, ONE, "", "", &starter(&w, OTHER_NEW, &seen, &inbox)).unwrap();
    assert!(got.starts_with(&format!("created claude session {OTHER_NEW} in ")), "{got}");
    assert_eq!(w.with(OTHER_NEW, |s| (s.settings.name.clone(), s.made_by.clone())), (None, Some(ONE.to_string())));
}

#[test]
fn a_session_of_that_name_that_is_off_goes_on_below_its_conversation_with_the_text() {
    let w = room();
    for kept in ["Critique", "critique", "Critique - made by Reviewer"] {
        put(&w, TWO, "agy", kept, Some(FOLDER), State::Disconnected);
        let (got, opened) = asked(&w, "agy", "Critique", "go on");
        assert!(got.as_ref().is_ok_and(|said| said.starts_with("no new session: ") && said.contains(TWO) && said.contains("goes on below its earlier conversation, and your prompt (5 B) was delivered")), "{kept}: {got:?}");
        assert_eq!(opened, [Some((TWO.to_string(), true))], "{kept}");
        let (got, opened) = asked(&w, "agy", "Critique", "");
        assert!(got.as_ref().is_ok_and(|said| said.contains("open again with its conversation. Send to it")), "{got:?}");
        assert_eq!(opened, [Some((TWO.to_string(), false))], "with nothing to do it is only opened");
    }
    let seen = Mutex::new(None);
    let kept = encode_target_with("agy", "folder", true, false, "Critique", None);
    perform_with(&w.shared, ONE, &kept, "go on", &|spec| { *seen.lock().unwrap() = spec.again.clone(); Ok(TWO.into()) }).unwrap();
    assert_eq!(seen.into_inner().unwrap(), Some(Again { session: TWO.into(), work: "go on".into(), anew: false }), "`resume` keeps the conversation it had");
    let refused = perform_with(&w.shared, ONE, &encode_target("agy", "folder", "Critique"), "", &|_| Err("busy"));
    assert!(refused.is_err_and(|e| e.starts_with("busy: ")), "one that cannot be opened is no reason to make a second");
}

#[test]
fn of_several_with_the_name_the_running_one_counts_and_then_the_one_last_used() {
    let w = room();
    put(&w, TWO, "claude", "Critique", Some(FOLDER), State::Disconnected);
    put(&w, THREE, "claude", "Critique", Some(FOLDER), State::Disconnected);
    w.with(TWO, |s| s.last_active_at = 10);
    w.with(THREE, |s| s.last_active_at = 20);
    assert_eq!(asked(&w, "claude", "Critique", "").1, [Some((THREE.to_string(), false))]);
    w.with(TWO, |s| s.state = State::Running);
    let (got, opened) = asked(&w, "claude", "Critique", "");
    assert!(got.is_ok_and(|said| said.contains(TWO) && said.contains("open and ready")) && opened.is_empty());
    let (got, opened) = asked(&w, "claude", "Critique", "text");
    assert!(got.is_err_and(|e| e.starts_with("conflict: ") && e.contains(TWO) && e.contains("nothing was sent")) && opened.is_empty());
}

#[test]
fn a_name_that_means_another_session_is_refused_and_one_that_is_gone_or_off_elsewhere_is_free() {
    let w = room();
    let refused = |kind: &str, name: &str, why: &str| {
        let (got, opened) = asked(&w, kind, name, "p");
        assert!(got.as_ref().is_err_and(|e| e.starts_with("conflict: ") && e.contains(why)) && opened.is_empty(), "{name}: {got:?}");
    };
    refused("claude", "writer", "this session itself");
    put(&w, TWO, "agy", "Critique", Some(FOLDER), State::Disconnected);
    refused("claude", "Critique", "a session of agy");
    put(&w, TWO, "claude", "Critique", Some("/work/other"), State::Running);
    refused("claude", "Critique", "another folder");
    let free = |why: &str| assert_eq!(asked(&w, "claude", "Critique", "p").1, [None], "{why}");
    w.with(TWO, |s| s.state = State::Disconnected);
    free("off, in another folder");
    put(&w, TWO, "claude", "Critique", Some(FOLDER), State::Disconnected);
    w.with(TWO, |s| s.purged = true);
    free("deleted");
    put(&w, THREE, "claude", "Critique 2", Some(FOLDER), State::Running);
    free("a longer name is another name");
}

#[test]
fn the_card_says_that_a_session_is_opened_again_and_resume_alone_is_explained_for_agy() {
    let w = room();
    let ask = json!({"kind": "agy", "name": "Critique", "resume": true, "prompt": "p"});
    let why = make(&w, ONE, ask.clone()).unwrap_err();
    assert!(why.starts_with("bad_request: ") && why.contains("Give the `name` of its session"), "{why}");
    put(&w, TWO, "agy", "Critique", Some(FOLDER), State::Disconnected);
    waits(&w, ONE, ask);
    let card = cards(&w, ONE)[0]["prompt"].as_str().unwrap().to_string();
    assert!(card.contains("goes on in the session of that name, which is off"), "{card}");
}

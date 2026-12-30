//! The tool `create` (`S04c`, extended in `M09-P02`): an agent asks to open a new `Claude`, `Codex` or `agy` session tab, optionally with an initial prompt and optionally in
//! `"global"` scope. Like `send`, it is done at the call when the person's setting lets sessions go on with no question (`agent_talk`, the default; M31-P07x); else the call leaves an
//! approval card on the caller's row (`pending`), and the session is made once for each human `allow`. Arbitrary `cwd`, `mode`, `account`, `model`, `effort`, and `from` arguments from the agent are ignored (`mode` is always `"auto"`, matching Lico's
//! standard bypass + in-window prompt-tool session mode). `folder` (M33-P20, the owner's words of 2026-12-27) names another folder of this computer for it, checked as a folder the person types is. Same-provider creation inherits the caller's account, model, and effort; cross-provider creation (`Claude` -> `Codex`
//! or `Codex` -> `Claude`) resolves the target provider's matching default account and uses that provider's default model/effort. Every running agent-created session counts
//! against `PER_CALLER` (4) and `IN_ALL` (8), and counts the new session one step further than its maker (`hops`) whether or not an initial prompt is sent.

use serde_json::{json, Map, Value};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use crate::call_limits::{self, Window};
use crate::core::{self, Shared};
use crate::kept::Settings;
use lico_text::leads;
use crate::pending::{self, Asked, Request};
use crate::seat;
use crate::session::State;
use crate::transfer::{self, By};

/// Sessions of one caller that are running, and of all callers.
pub const PER_CALLER: usize = 4;
pub const IN_ALL: usize = 8;
/// What the name an agent gives may hold. The session is called exactly that (M33-P51, the owner's words of 2026-12-29): who made it is kept in the registry (`made_by`), not in its name.
pub const NAME_CHARS: usize = seat::NAME_CHARS;
const FOLDER_CHARS: usize = 40;
const FOLDER_LEAST: usize = 16; // what the card shows of a folder at the least, when it has to give way
const DEFAULT: &str = "the program's default";
const STARTS: &str = "starts at once on the account's allowance";
const OPENS_READY: &str = "opens an empty ready tab";

thread_local! {
    /// What `session.create` answered to the creation made on this thread (read by `make` right after the start: whether a chat was continued).
    static RESUMED: std::cell::RefCell<Option<Map<String, Value>>> = const { std::cell::RefCell::new(None) };
}

/// Opens a session that is off, in an empty context or as it was, and gives it its work.
pub(crate) type OpenAgain = fn(&Arc<Shared>, &str, bool, Option<&dyn Fn() -> core::Reply>) -> Result<(), &'static str>;
/// Set at the start of the host (`parts::register`): this module is below the socket and does not name it.
pub(crate) static OPEN_AGAIN: OnceLock<OpenAgain> = OnceLock::new();

/// What a new session is started with.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub kind: &'static str,
    pub settings: Settings,
    pub account: Option<String>,
    pub mode: &'static str,
    /// The session that is opened again instead of a new one: then nothing else of this counts.
    pub again: Option<Again>,
}

/// A session that is off and has the name that was asked for: the owner's rule is that a name is one session, which goes on below its earlier conversation (2026-12-29).
#[derive(Clone, Debug, PartialEq)]
pub struct Again {
    pub session: String,
    /// What the caller gives it to do; empty: it is only opened.
    pub work: String,
    /// It goes on in an empty context that knows the last turns, below one line `[new context]`; else in the conversation it had.
    pub anew: bool,
}

/// The tool `create`, for the session that holds the token.
pub fn create(shared: &Arc<Shared>, caller: &str, arguments: &Map<String, Value>) -> Result<String, String> {
    pending::sweep(shared, caller);
    let checked = wanted(shared, caller, arguments, call_limits::window(), Instant::now());
    match checked {
        Ok(it) if pending::unasked(shared) => perform(shared, caller, &it.target, &it.prompt).map(|done| json!({"created": done.starts_with("created "), "message": done}).to_string()),
        checked => {
            let done = checked.and_then(|it| put_card(shared, caller, &it, pending::held_text()));
            eprintln!("{}", audit_line(caller, &done.as_ref().map_or_else(|e| e.split(':').next().unwrap_or_default(), |_| "asked")));
            done
        }
    }
}

/// A creation that was checked: what the person is shown of it, and what `perform` needs.
struct Wanted {
    target: String,
    who: String,
    card: String,
    prompt: String,
}

/// What the model reads when the arguments are not a valid `create`.
fn needs() -> String {
    format!(
        "bad_request: create accepts optional `kind` ('claude', 'codex' or 'agy'), `scope` ('folder' or 'global'), `folder` (an absolute path on this computer, not with `scope` 'global'), `prompt` (not only characters that draw nothing), and a plain `name` of at most {NAME_CHARS} characters"
    )
}

fn parse_optional_kind(value: Option<&Value>) -> Result<Option<&'static str>, String> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("claude") => Ok(Some("claude")),
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("codex") => Ok(Some("codex")),
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("agy") => Ok(Some("agy")),
        Some(_) => Err(needs()),
    }
}

fn parse_optional_scope(value: Option<&Value>) -> Result<&'static str, String> {
    match value {
        None | Some(Value::Null) => Ok("folder"),
        Some(Value::String(s)) if s.trim().is_empty() || s.trim().eq_ignore_ascii_case("folder") => Ok("folder"),
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("global") => Ok("global"),
        Some(_) => Err(needs()),
    }
}

/// `resume`: true continues the latest chat of the folder (a real boolean, or the words true and false from a model that writes strings).
fn parse_optional_flag(value: Option<&Value>) -> Result<bool, String> {
    match value {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("true") => Ok(true),
        Some(Value::String(s)) if s.trim().is_empty() || s.trim().eq_ignore_ascii_case("false") => Ok(false),
        Some(_) => Err(needs()),
    }
}

/// `account`: only `native` is a choice an agent may make (the provider's own default home); any other value is ignored, as every argument the tool does not know is: the host
/// chooses the account, never an agent.
fn parse_optional_native(value: Option<&Value>) -> Result<bool, String> {
    match value {
        None | Some(Value::Null) => Ok(false),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(false),
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("native") => Ok(true),
        Some(_) => Ok(false),
    }
}

/// `folder`: another folder than the caller's, as the check of a folder the person types gives it back.
fn parse_optional_folder(shared: &Shared, scope: &str, value: Option<&Value>) -> Result<Option<String>, String> {
    let said = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => return Ok(None),
        Some(Value::String(s)) if scope != "global" => s.trim(),
        Some(_) => return Err(needs()),
    };
    crate::folder_check::check_folder(shared, said).map(Some).map_err(|why| if why == "bad_request" { needs() } else { format!("{why}: the folder {said:?} cannot be the folder of a session; give the absolute path of a folder that is there") })
}

/// The provider whose account, model and effort a new session of the same kind takes from its maker.
fn provider_of(provider: &'static str) -> &'static str {
    if matches!(provider, "claude" | "codex" | "agy") { provider } else { "claude" }
}

/// The target the approval carries: the resume request rides in the scope field and another folder at the end, so what a yes allows is exactly what the card showed.
fn encode_target_with(kind: &str, scope: &str, resume: bool, native: bool, name: &str, folder: Option<&str>) -> String {
    let folder = folder.map(|f| format!("\t{f}")).unwrap_or_default();
    format!("{kind}\t{scope}{}{}\t{name}{folder}", if resume { "+resume" } else { "" }, if native { "+native" } else { "" })
}

/// (kind, scope, resume, native, name, another folder): the flags ride in the scope field, as the card showed them.
fn decode_target(target: &str) -> (Option<&'static str>, &'static str, bool, bool, &str, Option<&str>) {
    let mut parts = target.splitn(4, '\t'); // (neither a name nor a folder that was checked holds a tab)
    match (parts.next(), parts.next(), parts.next()) {
        (Some(k), Some(sc), Some(name)) => {
            let kind = match k {
                "codex" => "codex",
                "agy" => "agy",
                _ => "claude",
            };
            let mut flags = sc.split('+');
            let scope = if flags.next() == Some("global") { "global" } else { "folder" };
            let flags: Vec<&str> = flags.collect();
            (Some(kind), scope, flags.contains(&"resume"), flags.contains(&"native"), name, parts.next())
        }
        _ => (None, "folder", false, false, target, None),
    }
}

fn kind_word(caller_provider: &str, target_kind: &str) -> &'static str {
    match (caller_provider, target_kind) {
        (_, "codex") => "codex session",
        (_, "agy") => "agy session",
        ("codex" | "agy", "claude") => "claude session",
        _ => "session",
    }
}

fn shown_place(scope: &str, cwd: Option<&str>, folder_limit: usize) -> String {
    match (scope, cwd) {
        ("global", _) => "in global scope".to_string(),
        (_, Some(folder)) => format!("in '{}'", cut_start(folder, folder_limit)),
        (_, None) => "in a scratch folder".to_string(),
    }
}

fn resolve_target_choices(
    shared: &Shared,
    caller_provider: &str,
    caller_account: Option<&str>,
    caller_settings: &Settings,
    target_kind: &'static str,
) -> (Option<String>, Option<String>, Option<String>) {
    if target_kind == caller_provider {
        // a session without an account runs in the provider's own default home: its new session of the same kind stays there (never moved to a managed account)
        let own = caller_account.map(str::to_string).or_else(|| crate::native::id_of(target_kind).filter(|_| crate::accounts::of(shared).lock().unwrap().any_for(target_kind)).map(str::to_string));
        return (
            own,
            caller_settings.model.clone(),
            caller_settings.effort.clone(),
        );
    }
    let accs = crate::accounts::of(shared).lock().unwrap();
    let caller_ssh = caller_account.and_then(|id| accs.ssh_host(id));
    let snapshot = accs.list_snapshot();
    let picked = accs
        .default_for(target_kind)
        .filter(|a| a.ssh_host == caller_ssh)
        .map(|a| a.id.clone())
        .or_else(|| snapshot.iter().find(|a| a.provider == target_kind && a.ssh_host == caller_ssh).map(|a| a.id.clone()))
        .or_else(|| accs.default_for(target_kind).map(|a| a.id.clone()))
        .or_else(|| snapshot.iter().find(|a| a.provider == target_kind).map(|a| a.id.clone()));
    (picked, None, None)
}

/// Checks a call and says what it would make. Every call counts, a refused one too.
fn wanted(shared: &Shared, caller: &str, arguments: &Map<String, Value>, window: &Mutex<Window>, now: Instant) -> Result<Wanted, String> {
    call_limits::counted(window, caller, now)?;
    let requested_kind = parse_optional_kind(arguments.get("kind"))?;
    let scope = parse_optional_scope(arguments.get("scope"))?;
    let resume = parse_optional_flag(arguments.get("resume"))?;
    let native = parse_optional_native(arguments.get("account"))?;
    let folder = parse_optional_folder(shared, scope, arguments.get("folder"))?;
    let (cleaned_prompt, removed) = match arguments.get("prompt") {
        None | Some(Value::Null) => (String::new(), 0),
        Some(Value::String(raw)) if raw.is_empty() => (String::new(), 0),
        Some(Value::String(raw)) => {
            let cleaned = leads::agent_text(raw);
            if cleaned.text.is_empty() || crate::wire::shows_nothing(&cleaned.text) {
                return Err(needs());
            }
            (cleaned.text, cleaned.removed)
        }
        Some(_) => return Err(needs()),
    };
    let name = match arguments.get("name") {
        None | Some(Value::Null) => "",
        Some(Value::String(name)) => name.trim(),
        Some(_) => return Err(needs()),
    };
    if name.chars().count() > NAME_CHARS || (!name.is_empty() && (!crate::wire::valid_name(name) || leads::agent_text(name).removed > 0)) {
        return Err(needs());
    }
    let mut name = plain(name);
    if let (true, Some(title)) = (name.is_empty(), folder.as_deref().and_then(seat::title)) {
        name = title;
    }
    let found = core::find(shared, caller).ok_or("session_exited: this session has ended")?;
    let (caller_provider, parent_cwd, caller_account, caller_settings) = {
        let s = found.lock().unwrap();
        let provider = provider_of(s.provider);
        (
            provider,
            s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone()),
            s.account.clone().filter(|_| provider == s.provider), // (the account of a local model is no account of the provider it is taken for)
            s.settings.clone(),
        )
    };
    within_caps(shared, caller)?;
    let target_kind = requested_kind.unwrap_or(caller_provider);
    let cwd = if scope == "global" { None } else { folder.clone().or(parent_cwd) };
    if resume && cwd.is_none() {
        return Err("bad_request: resume continues the latest chat of a folder; the scope is global or this session has no folder".into());
    }
    let there = seat::holder(shared, cwd.as_deref(), &name).filter(|there| there.here);
    if resume && target_kind == "agy" && there.is_none() {
        return Err("bad_request: `resume` does not find the latest chat of agy. Give the `name` of its session in that folder: it is opened again with its conversation. Or leave `resume` out for a new session".into());
    }
    let (_, model, effort) = resolve_target_choices(shared, caller_provider, caller_account.as_deref(), &caller_settings, target_kind);
    let mut chosen = chosen_words_for(model.as_deref(), effort.as_deref());
    if native {
        if !crate::native::enabled(shared, target_kind) {
            return Err(format!("native_off: the person has not turned on {} for {target_kind}", crate::native::label(shared, target_kind)));
        }
        chosen.push_str(&format!(" | account: {}", crate::native::label(shared, target_kind)));
    }
    if there.is_some_and(|there| !there.running) {
        chosen.push_str(" | goes on in the session of that name, which is off");
    } else if resume {
        chosen.push_str(" | continues the latest chat here if one exists");
    }
    let kword = kind_word(caller_provider, target_kind);
    let shown = shown_place(scope, cwd.as_deref(), FOLDER_CHARS);
    let named = if name.is_empty() { String::new() } else { format!(" '{name}'") };
    let who = format!("creation of a new {kword}{named} {shown}");
    let card = card_of_spec(kword, scope, &name, cwd.as_deref(), &chosen, &cleaned_prompt, removed);
    Ok(Wanted { target: encode_target_with(target_kind, scope, resume, native, &name, folder.as_deref()), who, card, prompt: cleaned_prompt })
}

/// The question to the person: nothing is made until they say yes.
fn put_card(shared: &Shared, caller: &str, wanted: &Wanted, held: &Arc<AtomicUsize>) -> Result<String, String> {
    let Wanted { target, who, card, prompt } = wanted;
    let (id, again) = match pending::ask(shared, caller, &Request { tool: "create", target, who, card, text: prompt }, pending::now(), held)? {
        Asked::New(id) => (id, false),
        Asked::Again(id) => (id, true),
    };
    let mut reply = json!({
        "status": "pending", "approval_id": id,
        "message": format!("Nothing was made yet. The person has been asked to approve the {who}. Lico will tell you here when they decide; you can end your turn. A restart of Lico drops the request."),
    });
    if again {
        reply["already_pending"] = json!(true);
    }
    Ok(reply.to_string())
}

fn chosen_words_for(model: Option<&str>, effort: Option<&str>) -> String {
    match (model, effort) {
        (None, None) => "model: the program's default".to_string(),
        (m, e) => format!("model: {}, effort: {}", m.unwrap_or(DEFAULT), e.unwrap_or(DEFAULT)),
    }
}

#[cfg(test)]
fn chosen_words(settings: &Settings) -> String {
    chosen_words_for(settings.model.as_deref(), settings.effort.as_deref())
}

#[cfg(test)]
fn card_of(name: &str, cwd: Option<&str>, chosen: &str, prompt: &str, removed: usize) -> String {
    card_of_spec("session", "folder", name, cwd, chosen, prompt, removed)
}

fn card_of_spec(kword: &str, scope: &str, name: &str, cwd: Option<&str>, chosen: &str, prompt: &str, removed: usize) -> String {
    let length = |text: &str| text.chars().count();
    let action = if prompt.is_empty() { OPENS_READY } else { STARTS };
    let words = format!(" | mode: auto (bypass) | {chosen} | {action}");
    let head = |name: &str, folder: usize| {
        let named = if name.is_empty() { String::new() } else { format!(" '{name}'") };
        let shown = shown_place(scope, cwd, folder);
        format!("create {kword}{named} {shown}{words}")
    };
    let whole = head(name, FOLDER_CHARS);
    if !prompt.is_empty() && length(&whole) + length(&call_limits::card_tail(prompt, removed)) + 2 <= call_limits::CARD_CHARS {
        return call_limits::card_line(&whole, prompt, removed);
    }
    if length(&whole) <= call_limits::CARD_CHARS {
        return whole;
    }
    let bare = head("", FOLDER_CHARS);
    let room = call_limits::CARD_CHARS.saturating_sub(length(&bare) + 3);
    if room >= 2 {
        let kept: String = name.chars().take(room - 1).collect();
        return head(&format!("{}\u{2026}", kept.trim_end()), FOLDER_CHARS);
    }
    if length(&bare) <= call_limits::CARD_CHARS {
        return bare;
    }
    (FOLDER_LEAST..FOLDER_CHARS).rev().map(|count| head("", count)).find(|card| length(card) <= call_limits::CARD_CHARS).unwrap_or_else(|| head("", FOLDER_LEAST))
}

/// A name as the card shows it and the session gets it: the characters that would end the card's quote or split its fields (and a header) become `_`, the way a label does.
fn plain(name: &str) -> String {
    if name.is_empty() { String::new() } else { transfer::label("", Some(name), None) }
}

/// A folder cut from its start so that its end shows, in at most `count` characters.
fn cut_start(folder: &str, count: usize) -> String {
    let length = folder.chars().count();
    if length <= count {
        return folder.to_string();
    }
    format!("\u{2026}{}", folder.chars().skip(length - (count - 1)).collect::<String>())
}

/// How many running sessions were made by agents: (by `caller`, by anyone). A session that ended, was closed or was deleted is not running.
fn running_made(shared: &Shared, caller: &str) -> (usize, usize) {
    let all: Vec<_> = shared.sessions.read().unwrap().clone();
    let (mut mine, mut anyone) = (0, 0);
    for found in all {
        let s = found.lock().unwrap();
        if let (false, State::Running, Some(by)) = (s.purged, s.state, &s.made_by) {
            anyone += 1;
            mine += usize::from(by == caller);
        }
    }
    (mine, anyone)
}

/// Err: the refusal when `caller` may not have another session made, in the words the model reads.
fn within_caps(shared: &Shared, caller: &str) -> Result<(), String> {
    let (mine, anyone) = running_made(shared, caller);
    if mine >= PER_CALLER {
        return Err(format!("send_limit: {mine} sessions that you made are running; the limit is {PER_CALLER} for one session and {IN_ALL} in all; ask the person to close one, or wait until one has ended"));
    }
    if anyone >= IN_ALL {
        return Err(format!("send_limit: {anyone} sessions that agents made are running; the limit is {IN_ALL} in all and {PER_CALLER} for one session; ask the person to close one, or wait until one has ended"));
    }
    Ok(())
}

/// What the person's yes does: make the session, once.
pub(crate) fn perform(shared: &Arc<Shared>, caller: &str, target: &str, prompt: &str) -> Result<String, String> {
    perform_with(shared, caller, target, prompt, &|spec| {
        if let Some(again) = &spec.again {
            let give = || crate::flags::with_create_prompt(|| transfer::send(shared, Some(caller), &again.session, "text", &again.work, By::Session));
            let open = OPEN_AGAIN.get().ok_or("unsupported")?;
            return open(shared, &again.session, again.anew, (!again.work.is_empty()).then_some(&give)).map(|()| again.session.clone());
        }
        let made = crate::new_session::session_create(shared, spec.kind, 0, 0, 0, spec.account.as_deref(), spec.mode, spec.settings.clone());
        if spec.settings.resume_latest || spec.settings.resume_id.is_some() {
            crate::lifecycle::log_resume("session.create", "", spec.settings.resume_id.as_deref(), spec.settings.resume_latest, false, Some("host:agent_create"), &made);
        }
        let made = made?;
        let id = made["session"].as_str().unwrap_or_default().to_string();
        RESUMED.with(|slot| *slot.borrow_mut() = Some(made));
        Ok(id)
    })
}

/// The yes, with the start of the program as `start` (the host's own, or a stand-in in a test). One at a time, so that the caps checked here hold for the session made here.
fn perform_with(shared: &Arc<Shared>, caller: &str, target: &str, prompt: &str, start: &dyn Fn(&Spec) -> Result<String, &'static str>) -> Result<String, String> {
    let _one = creating().lock().unwrap_or_else(|e| e.into_inner());
    let done = make(shared, caller, target, prompt, start);
    eprintln!("{}", audit_line(caller, &done.as_ref().map_or_else(|e| e.split(':').next().unwrap_or_default(), |_| "created")));
    done
}

fn make(shared: &Arc<Shared>, caller: &str, target: &str, prompt: &str, start: &dyn Fn(&Spec) -> Result<String, &'static str>) -> Result<String, String> {
    let (requested_kind, scope, resume, native, name, folder) = decode_target(target);
    let found = core::find(shared, caller).filter(|found| {
        let s = found.lock().unwrap();
        !s.purged && s.state == State::Running
    });
    let Some(found) = found else { return Err(call_limits::refusal("session_exited")) };
    let (caller_provider, parent_cwd, caller_account, hops, caller_settings) = {
        let s = found.lock().unwrap();
        let parent_cwd = s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone());
        let provider = provider_of(s.provider);
        (
            provider,
            parent_cwd.clone(),
            s.account.clone().filter(|_| provider == s.provider), // (the account of a local model is no account of the provider it is taken for)
            s.incoming_hops,
            s.settings.clone(),
        )
    };
    within_caps(shared, caller)?;
    let target_kind = requested_kind.unwrap_or(caller_provider);
    let cwd = if scope == "global" { None } else { folder.map(str::to_string).or(parent_cwd) };
    let (mut account, model, effort) = resolve_target_choices(shared, caller_provider, caller_account.as_deref(), &caller_settings, target_kind);
    if native {
        account = crate::native::id_of(target_kind).map(str::to_string);
    }
    let sits = folder.filter(|f| !name.is_empty() && seat::title(f).as_deref() == Some(name));
    if let Some(there) = seat::holder(shared, cwd.as_deref(), name).filter(|there| there.here || sits.is_none()) {
        return holds(caller, &there, name, target_kind, sits.is_some(), resume, prompt, start);
    }
    let begins = if sits.is_some() && prompt.is_empty() && !resume { seat::first_words(name) } else { prompt.to_string() };
    let prompt = begins.as_str();
    let called = if name.is_empty() { String::new() } else { format!(" '{name}'") };
    let spec = Spec {
        kind: target_kind,
        settings: Settings { cwd: cwd.clone(), name: Some(name.to_string()).filter(|name| !name.is_empty()), model, effort, resume_latest: resume, ..Settings::default() },
        account,
        mode: "auto",
        again: None,
    };
    RESUMED.with(|slot| slot.borrow_mut().take());
    let id = start(&spec).map_err(start_words)?;
    let answer = RESUMED.with(|slot| slot.borrow_mut().take());
    let (already_open, resume_words) = resume_words(resume, answer.as_ref());
    if already_open && !prompt.is_empty() {
        return Err(format!("conflict: the latest chat there is already open in session {id}, which this call did not make; nothing was sent. Send to it with its id (that asks the person)."));
    }
    let Some(new) = core::find(shared, &id) else { return Err(call_limits::refusal("unknown_session")) };
    let place = match (scope, &cwd) {
        ("global", _) => "in global scope".to_string(),
        (_, Some(folder)) => format!("in '{folder}'"),
        (_, None) => "in a scratch folder".to_string(),
    };
    if prompt.is_empty() {
        {
            let mut s = new.lock().unwrap();
            s.made_by = Some(caller.to_string());
            s.incoming_hops = hops + 1;
            s.hops_set_at = crate::session::now_secs();
            crate::flags::mark_dirty(); // (kept: the limits hold over a new version of the host)
        }
        if already_open {
            return Ok(format!("no new session: {resume_words} Session {id} is the tab, open and ready. Send to it with its id to talk to it."));
        }
        return Ok(format!(
            "created {target_kind} session {id}{called} {place}, mode: auto (bypass){resume_words}; the new tab is open and ready (no initial prompt sent). Send to it with its id to talk to it."
        ));
    }
    let generation = {
        let mut s = new.lock().unwrap();
        s.made_by = Some(caller.to_string());
        crate::flags::mark_dirty();
        s.generation as i64
    };
    match crate::flags::with_create_prompt(|| transfer::send(shared, Some(caller), &id, "text", prompt, By::Session)) {
        Ok(done) => {
            let kword = kind_word(caller_provider, target_kind);
            Ok(format!(
                "created {kword} {id}{called} {place}, mode: auto (bypass){resume_words}; the first prompt ({}) was delivered ({}). It is working on it; send to it with its id to talk to it.",
                lico_util::size::size_text(prompt.len()),
                done["delivery"].as_str().unwrap_or("inline")
            ))
        }
        Err(code) => {
            let _ = core::session_purge(shared, &id, generation);
            Err(call_limits::refusal(code))
        }
    }
}

/// The answer when a session has the name already: no second one is made (M33-P51). One that is off is opened again and goes on below its earlier conversation with what the caller gives it. One that runs is at work for somebody: the caller is told its id, and sends.
fn holds(caller: &str, there: &seat::Holder, name: &str, kind: &'static str, sits: bool, resume: bool, prompt: &str, start: &dyn Fn(&Spec) -> Result<String, &'static str>) -> Result<String, String> {
    let (id, its) = (&there.id, there.kind);
    if id == caller {
        return Err(format!("conflict: '{name}' is the name of this session itself; nothing was made. Give the new one another name."));
    }
    if !there.here {
        return Err(format!("conflict: '{name}' is the name of session {id}, which works in another folder; nothing was made. Send to it with its id, or give the new one another name."));
    }
    if there.running && prompt.is_empty() {
        return Ok(format!("no new session: '{name}' works on that folder already. It is session {id}, open and ready. Send to it with its id to talk to it."));
    }
    if there.running {
        return Err(format!("conflict: '{name}' works on that folder already, in session {id}; nothing was sent. Send your text to it with its id."));
    }
    if its != kind && !sits {
        return Err(format!("conflict: '{name}' is a session of {its} in that folder ({id}), which is off; nothing was made. Ask with `kind` '{its}' to have it opened again, or give the new one another name."));
    }
    let again = Again { session: id.clone(), work: prompt.to_string(), anew: !resume && !prompt.is_empty() };
    start(&Spec { kind, settings: Settings::default(), account: None, mode: "auto", again: Some(again) }).map_err(start_words)?;
    if prompt.is_empty() {
        return Ok(format!("no new session: '{name}' of that folder was off. It is session {id}, and it is open again with its conversation. Send to it with its id to talk to it."));
    }
    let size = lico_util::size::size_text(prompt.len());
    Ok(format!("no new session: '{name}' of that folder was off. It is session {id}: it goes on below its earlier conversation, and your prompt ({size}) was delivered. It is working on it; send to it with its id to talk to it."))
}

/// What the model reads about the chat: (the tab was already open, the sentence). Empty when no resume was asked.
fn resume_words(asked: bool, answer: Option<&Map<String, Value>>) -> (bool, String) {
    if !asked {
        return (false, String::new());
    }
    let Some(answer) = answer else { return (false, String::new()) };
    if answer.get("resumed") != Some(&json!(true)) {
        let extra = answer.get("others").and_then(crate::chats::sentence).map_or(String::new(), |hint| format!(" ({hint})"));
        return (false, format!("; there was no earlier chat there, so it is a new one{extra}"));
    }
    let chat = &answer["resumed_chat"];
    let turns = chat["turns"].as_u64().map_or(String::new(), |n| format!(", {n} turns"));
    let said = format!("the latest chat there ('{}'{turns})", chat["title"].as_str().unwrap_or("untitled"));
    if answer.get("already_open") == Some(&json!(true)) {
        (true, format!("{said} was already open."))
    } else {
        (false, format!("; it continues {said}"))
    }
}

/// What the model reads when the program could not be started.
fn start_words(code: &str) -> String {
    let what = match code {
        "busy" => "the host could not start the session just now; try again in a moment",
        "unknown_account" => "the account of this session is not there any more",
        "chat_running_elsewhere" => "that chat is being written by a program running elsewhere (another terminal); it is not resumed from here, and nothing was started. Ask again without resume for a new session",
        "option_unavailable" => "the program does not offer what was asked: the model, the effort or the way to begin",
        folder if folder.starts_with("folder_") => "the folder of this session is not usable any more",
        _ => "the host refused it",
    };
    format!("{code}: {what}")
}

fn creating() -> &'static Mutex<()> {
    static ONE: OnceLock<Mutex<()>> = OnceLock::new();
    ONE.get_or_init(Mutex::default)
}

/// The one line the host logs for a call of `create`: the tool, the session and how it came out; never a word of the prompt or the name.
fn audit_line(session: &str, result: &str) -> String {
    format!("lico-host: call session={session} tool=create result={result}")
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/create/tests.rs"]
mod tests;

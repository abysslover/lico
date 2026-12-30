//! What the box of a session says of its contexts (`M33-P59`, the owner's wish of 2026-12-30): the name of the tab stays when a session goes on with an empty context, and the number tells them apart. First the
//! one that goes on: its number, the program, the account as the window names it, the models that answered in it and since when; then the ones before it, the newest first, as many as the host says.

use serde_json::Value;

use super::hovertip::program;
use super::ui::{back_at, Row};

/// One context as the status names it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stood {
    number: u64,
    provider: String,
    account: String,
    since: u64,
    until: u64,
    models: Vec<String>,
}

fn one(value: &Value) -> Option<Stood> {
    let text = |key: &str| super::clean_line(value[key].as_str().unwrap_or(""));
    let models = value["models"].as_array().into_iter().flatten().filter_map(Value::as_str).map(super::clean_line).collect();
    Some(Stood { number: value["number"].as_u64()?, provider: text("provider"), account: text("account"), since: value["since"].as_u64().unwrap_or(0), until: value["until"].as_u64().unwrap_or(0), models })
}

/// The contexts of an entry of the status, the one that goes on first; none for a session that was not counted, or of a host that does not count.
pub(crate) fn of(entry: &Value) -> Vec<Stood> {
    let said = &entry["contexts"];
    one(said).into_iter().chain(said["before"].as_array().into_iter().flatten().filter_map(one)).collect()
}

/// What tells who answered: the number, the program, the account and the models; what is not known is left out.
fn who(c: &Stood, account: String) -> String {
    let program = Some(program(&c.provider)).filter(|p| !p.is_empty()).unwrap_or(&c.provider).to_string();
    [format!("#{}", c.number), program, account, c.models.join(", ")].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ")
}

/// The line of the context that goes on, and those of the ones before it. `label` is the name the window has for an account; one of before says its account only when it was another.
pub(super) fn lines(row: &Row, now: u64, label: impl Fn(&str) -> String) -> Vec<String> {
    let Some((stands, before)) = row.contexts.split_first() else { return Vec::new() };
    let named = |account: &str| if account.is_empty() { String::new() } else { label(account) };
    let own = if stands.account.is_empty() { row.native.clone() } else { named(&stands.account) };
    let since = if stands.since > 0 { format!(", since {}", back_at(now, stands.since)) } else { String::new() };
    let mut out = vec![format!("Context {}{since}", who(stands, own))];
    for c in before {
        let account = if c.account == stands.account { String::new() } else { named(&c.account) };
        let time = if c.since > 0 && c.until > 0 { format!(", {} - {}", back_at(now, c.since), back_at(now, c.until)) } else { String::new() };
        out.push(format!("{}{time}", who(c, account)));
    }
    out
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/contextlines_tests.rs"]
mod tests;

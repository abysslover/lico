//! The local-session choice of the new-session form (M16-P07): the servers a discovery found (and the one last used), the choice of server and model, the words for what is
//! missing, and the request `session.create` makes. Pure functions of the host's replies; nothing here draws, asks or keeps anything. Only loopback servers are offered, and a
//! server's key is never handled here (it is stored with `lico local-key`, and the words say so).

use serde_json::{json, Value};

/// One server the person can choose.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Server {
    /// `ADDRESS:PORT`, a loopback address.
    pub addr: String,
    /// `openai` or `ollama`.
    pub api: String,
    pub models: Vec<String>,
    pub wants_key: bool,
    /// The server the last local session used (offered even when no scan has been made).
    pub remembered: bool,
    /// Optional SSH host alias when tunneled to a remote machine (`M29-P02`).
    pub ssh_host: Option<String>,
}

/// Returns loopback OpenAI-compatible or Ollama servers from an `llm.discover` reply, tagging `ssh_host` and normalizing wildcard binds (`0.0.0.0`, `::`) to loopback.
pub(super) fn servers_for(reply: &Value, ssh_host: Option<&str>) -> Vec<Server> {
    let mut listed = Vec::new();
    let mut keyed = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for e in reply["endpoints"].as_array().into_iter().flatten() {
        let Some(api) = e["kind"].as_str().filter(|k| matches!(*k, "openai" | "ollama")) else { continue };
        if e["process"].as_str() == Some("ssh") {
            continue; // a server of another machine, reached through ssh: not a local server row
        }
        let host = match e["address"].as_str().unwrap_or("") {
            "0.0.0.0" => "127.0.0.1",
            "::" => "::1",
            other => other,
        };
        let text = if host.contains(':') { format!("[{host}]:{}", e["port"]) } else { format!("{host}:{}", e["port"]) };
        let Some(addr) = lico_driver::parse_endpoint(&text) else { continue };
        let addr_str = addr.to_string();
        if seen.contains(&addr_str) {
            continue;
        }
        seen.push(addr_str.clone());
        let models: Vec<String> = e["models"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        let wants_key = e["auth"].as_str() == Some("key_needed");
        let server = Server {
            addr: addr_str,
            api: api.to_string(),
            models,
            wants_key,
            remembered: false,
            ssh_host: ssh_host.map(str::to_string),
        };
        if !server.models.is_empty() {
            listed.push(server);
        } else if wants_key && ssh_host.is_none() {
            keyed.push(server);
        }
    }
    listed.extend(keyed);
    listed
}

fn valid_ssh_host(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 128
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(*c, b'.' | b'_' | b'-'))
}

/// The server of the host's `last` record when the last session was a local one.
pub(super) fn remembered(last: &Value) -> Option<Server> {
    if last["kind"].as_str() != Some("local") {
        return None;
    }
    let addr = lico_driver::parse_endpoint(last["endpoint"].as_str()?)?;
    let api = lico_driver::parse_api(last["api"].as_str()?)?;
    let model = last["model"].as_str().filter(|m| !m.is_empty())?;
    let ssh_host = match last.get("ssh_host") {
        None | Some(Value::Null) => None,
        Some(Value::String(h)) if valid_ssh_host(h) => Some(h.clone()),
        Some(_) => return None,
    };
    Some(Server { addr: addr.to_string(), api: api.word().to_string(), models: vec![model.to_string()], wants_key: false, remembered: true, ssh_host })
}

/// The scan's servers with the remembered one: first when the scan did not find it, marked when it did.
pub(super) fn merge(found: Vec<Server>, kept: Option<&Server>) -> Vec<Server> {
    let Some(kept) = kept else { return found };
    let mut found = found;
    match found.iter().position(|s| s.addr == kept.addr && s.ssh_host == kept.ssh_host) {
        Some(at) => {
            found[at].remembered = true;
            let mut first = found.remove(at);
            if !first.models.contains(&kept.models[0]) {
                first.models.push(kept.models[0].clone());
            }
            found.insert(0, first);
            found
        }
        None => std::iter::once(kept.clone()).chain(found).collect(),
    }
}

/// The row's value: where it listens and what it is.
pub(super) fn line(s: &Server) -> String {
    let mut parts = vec![s.api.clone()];
    if let Some(host) = &s.ssh_host {
        parts.push(format!("ssh:{host}"));
    }
    match (s.models.len(), s.wants_key) {
        (0, true) => parts.push("a key is needed".into()),
        (n, key) => {
            parts.push(format!("{n} model{}", if n == 1 { "" } else { "s" }));
            if key {
                parts.push("a key is needed".into());
            }
        }
    }
    if s.remembered {
        parts.push("used last".into());
    }
    format!("{}  {}", s.addr, parts.join(", "))
}

pub(super) fn empty_hint_for(ssh_host: Option<&str>) -> String {
    match ssh_host {
        Some(h) => format!("No server yet: press Enter on the Server row to look for model servers on ssh:{h}."),
        None => "No server yet: press Enter on the Server row to look for model servers on this machine.".into(),
    }
}

#[cfg(test)]
pub(super) fn empty_hint() -> String {
    empty_hint_for(None)
}

/// What the person is told about a server's key, if it wants one (local endpoints only).
pub(super) fn key_note(s: &Server) -> Option<String> {
    (s.ssh_host.is_none() && s.wants_key).then(|| format!("This server wants a key: lico local-key set {} (the key on standard input), then scan again.", s.addr))
}

/// Why the session cannot be started from this choice yet.
pub(super) fn problem(servers: &[Server], server: usize, model: &str) -> Option<String> {
    let Some(s) = servers.get(server) else {
        return Some(if servers.is_empty() { "press Enter on the Server row to look for model servers".into() } else { "choose a server".into() });
    };
    if s.wants_key && s.models.is_empty() {
        return Some(if s.ssh_host.is_some() {
            "this remote server wants a key and lists no models".into()
        } else {
            format!("this server wants a key before it lists its models: lico local-key set {}, then scan again", s.addr)
        });
    }
    if model.is_empty() {
        return Some("choose a model".into());
    }
    if !s.models.iter().any(|m| m == model) {
        return Some(format!("the model {model} is not listed by this server"));
    }
    None
}

/// The next (or previous) index in a list that wraps; 0 for an empty list.
pub(super) fn step(len: usize, current: usize, by: isize) -> usize {
    if len == 0 { 0 } else { (current as isize + by).rem_euclid(len as isize) as usize }
}

/// The model after `current` in the server's list (the first when `current` is not in it).
pub(super) fn model_after(s: &Server, current: &str, by: isize) -> String {
    match s.models.iter().position(|m| m == current) {
        Some(at) => s.models[step(s.models.len(), at, by)].clone(),
        None => s.models.first().cloned().unwrap_or_default(),
    }
}

/// Why a chat over ssh was not started, when it is the record of the conversation that could not be made in the home of the other computer (M30-P01).
pub(super) fn record_refusal(code: &str) -> Option<&'static str> {
    Some(match code {
        "remote_unsupported" => "That computer cannot run the small program that keeps the conversation there: it runs on Linux with an Intel, AMD or ARM processor.",
        "record_unreadable" => "The folder Lico keeps conversations in on that computer is open to other people, so nothing is written there.",
        "record_held" => "Another Lico has this conversation open.",
        "remote_full" => "That computer has no room left on its disk.",
        "remote_failed" => "That computer could not make the record of the conversation.",
        _ => return None,
    })
}

/// The `session.create` request: kind `local`, optional `ssh_host`, optional context `cwd`, no account; a name and a window only when given.
pub(super) fn request(s: &Server, model: &str, name: &str, context: u32, cwd: Option<&str>) -> Value {
    let mut request = json!({"op": "session.create", "kind": "local", "endpoint": s.addr, "api": s.api, "model": model});
    if let Some(host) = &s.ssh_host {
        request["ssh_host"] = json!(host);
    }
    if let Some(dir) = cwd.map(str::trim).filter(|d| !d.is_empty()) {
        request["cwd"] = json!(dir);
    }
    if !name.trim().is_empty() {
        request["name"] = json!(name.trim());
    }
    if context > 0 {
        request["context_tokens"] = json!(context);
    }
    request
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/local_rows_tests.rs"]
mod tests;
